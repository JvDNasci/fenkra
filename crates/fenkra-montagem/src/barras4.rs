// SPDX-License-Identifier: LGPL-2.1-or-later
//! Mecanismo de quatro barras: posição, velocidade, transmissão, síntese e estatística (B674).
//!
//! O plano é o caso do espacial em que os dois eixos são paralelos. Por isso a conta é uma só: a manivela
//! e o balancim giram em eixos quaisquer, e o acoplador liga as pontas por rótulas (RSSR). Com a manivela
//! num ângulo, o balancim sai de `E cos φ + F sen φ = G`, sem iteração.
//!
//! As fórmulas são as clássicas: Grashof para dizer quem dá a volta e Freudenstein para achar as barras
//! que passam por três pares de ângulos. Fontes em `docs/arquitetura/procedencia.md`.

use crate::{cross, dot, norm, sub, unit, V3};

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale(a: V3, k: f64) -> V3 {
    a.map(|x| x * k)
}

/// Barra que gira em torno de um eixo fixo: um ponto do eixo, a direção e o braço na posição zero.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Braco {
    pub centro: V3,
    pub eixo: V3,
    pub raio: V3,
}

impl Braco {
    /// Braço girado, do centro à ponta.
    fn em(&self, a: f64) -> V3 {
        let (u, r) = (self.eixo, self.raio);
        let axial = scale(u, dot(u, r));
        let p = sub(r, axial);
        add(axial, add(scale(p, a.cos()), scale(cross(u, r), a.sin())))
    }
    pub fn ponta(&self, a: f64) -> V3 {
        add(self.centro, self.em(a))
    }
    /// Tamanho do braço, na perpendicular ao eixo.
    pub fn braco(&self) -> f64 {
        norm(cross(self.eixo, self.raio))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quatro {
    pub entrada: Braco,
    pub saida: Braco,
    pub acoplador: f64,
}

/// Quem dá a volta inteira, pela regra de Grashof.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Classe {
    /// a manivela dá a volta e o balancim vai e volta
    ManivelaBalancim,
    /// o balancim é a barra menor: a volta inteira é do lado da saída
    BalancimManivela,
    /// as duas dão a volta
    DuplaManivela,
    /// as duas só oscilam; o acoplador dá a volta
    DuploBalancim,
    /// ninguém dá a volta
    TriploBalancim,
    /// as barras podem ficar todas em linha: o sentido ali não é certo
    PontoDeMudanca,
}

impl Classe {
    pub const TODAS: [Classe; 6] = [Classe::ManivelaBalancim, Classe::BalancimManivela, Classe::DuplaManivela, Classe::DuploBalancim, Classe::TriploBalancim, Classe::PontoDeMudanca];
    pub fn nome(self) -> &'static str {
        match self {
            Classe::ManivelaBalancim => "manivela e balancim",
            Classe::BalancimManivela => "balancim e manivela",
            Classe::DuplaManivela => "dupla manivela",
            Classe::DuploBalancim => "duplo balancim",
            Classe::TriploBalancim => "triplo balancim",
            Classe::PontoDeMudanca => "ponto de mudança",
        }
    }
}

/// Comprimentos: manivela, acoplador, balancim e base.
pub fn classe(l: [f64; 4]) -> Classe {
    let [a, b, c, d] = l;
    let (s, g) = (l.iter().copied().fold(f64::MAX, f64::min), l.iter().copied().fold(0., f64::max));
    let folga = l.iter().sum::<f64>() - 2. * (s + g);
    if folga.abs() < 1e-9 * g {
        Classe::PontoDeMudanca
    } else if folga < 0. {
        Classe::TriploBalancim
    } else if s == d {
        Classe::DuplaManivela
    } else if s == a {
        Classe::ManivelaBalancim
    } else if s == c {
        Classe::BalancimManivela
    } else {
        debug_assert!(s == b);
        Classe::DuploBalancim
    }
}

/// Uma posição do mecanismo para a manivela girando a 1 rad/s.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Posicao {
    /// ângulos em rad
    pub entrada: f64,
    pub saida: f64,
    pub a: V3,
    pub b: V3,
    /// velocidade da saída sobre a da entrada; o inverso é a multiplicação do torque
    pub razao: f64,
    /// ângulo de transmissão (rad), de 0 a 90°: 90° empurra em cheio, perto de 0 trava
    pub transmissao: f64,
}

impl Posicao {
    /// Torque que sai para cada 1 de torque que entra, sem atrito.
    pub fn vantagem(&self) -> f64 {
        1. / self.razao
    }
}

/// Resumo de uma volta da manivela.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Volta {
    pub inteira: bool,
    /// fração da volta em que o mecanismo fecha
    pub fecha: f64,
    /// amplitude da saída (rad); 2π quando ela também dá a volta
    pub curso: f64,
    pub transmissao_min: f64,
    /// tempo de ida sobre o de volta, com a manivela em velocidade constante
    pub razao_tempo: f64,
    pub razao_max: f64,
}

impl Quatro {
    pub fn plano([a, b, c, d]: [f64; 4]) -> Quatro {
        let z = [0., 0., 1.];
        Quatro { entrada: Braco { centro: [0.; 3], eixo: z, raio: [a, 0., 0.] }, saida: Braco { centro: [d, 0., 0.], eixo: z, raio: [c, 0., 0.] }, acoplador: b }
    }

    /// Eixos cruzados: `d` é a distância entre eles, medida na perpendicular comum (X), `torcao` o ângulo
    /// entre os dois (rad) e `s2`, `s4` quanto cada barra anda sobre o próprio eixo.
    pub fn espacial([a, b, c, d]: [f64; 4], torcao: f64, s2: f64, s4: f64) -> Quatro {
        let mut q = Quatro::plano([a, b, c, d]);
        let u = [0., -torcao.sin(), torcao.cos()];
        q.entrada.centro[2] = s2;
        q.saida.eixo = u;
        q.saida.centro = add(q.saida.centro, scale(u, s4));
        q
    }

    pub fn comprimentos(&self) -> [f64; 4] {
        let e = sub(self.saida.centro, self.entrada.centro);
        [self.entrada.braco(), self.acoplador, self.saida.braco(), norm(e)]
    }

    pub fn eh_plano(&self) -> bool {
        norm(cross(self.entrada.eixo, self.saida.eixo)) < 1e-9
            && dot(sub(self.entrada.ponta(0.), self.saida.ponta(0.)), self.entrada.eixo).abs() < 1e-9 * self.acoplador
    }

    /// Posição da saída com a manivela em `entrada`; `ramo` escolhe uma das duas montagens.
    pub fn em(&self, entrada: f64, ramo: bool) -> Option<Posicao> {
        let (u, r) = (self.saida.eixo, self.saida.raio);
        let a = self.entrada.ponta(entrada);
        let m = sub(a, self.saida.centro);
        // |m − r(φ)|² = b²
        let (e, f) = (dot(m, sub(r, scale(u, dot(u, r)))), dot(m, cross(u, r)));
        let g = (dot(m, m) + dot(r, r) - self.acoplador.powi(2)) / 2. - dot(m, u) * dot(r, u);
        let q = e.hypot(f);
        if g.abs() > q {
            return None;
        }
        let saida = f.atan2(e) + if ramo { 1. } else { -1. } * (g / q).acos();
        let b = self.saida.ponta(saida);
        let l = sub(b, a);
        // a distância entre as rótulas não muda: l·vB = l·vA
        let va = dot(l, cross(self.entrada.eixo, sub(a, self.entrada.centro)));
        let vb = dot(l, cross(u, sub(b, self.saida.centro)));
        let transmissao = (vb.abs() / (self.acoplador * self.saida.braco())).min(1.).asin();
        Some(Posicao { entrada, saida, a, b, razao: va / vb, transmissao })
    }

    /// Posições de uma volta, seguidas sem pular de 2π; `None` onde o mecanismo não fecha.
    pub fn curva(&self, ramo: bool, n: usize) -> Vec<Option<Posicao>> {
        let mut antes: Option<f64> = None;
        (0..n)
            .map(|i| {
                let mut p = self.em(i as f64 * std::f64::consts::TAU / n as f64, ramo)?;
                if let Some(a) = antes {
                    p.saida -= ((p.saida - a) / std::f64::consts::TAU).round() * std::f64::consts::TAU;
                }
                antes = Some(p.saida);
                Some(p)
            })
            .collect()
    }

    pub fn volta(&self, ramo: bool, n: usize) -> Volta {
        let l = self.curva(ramo, n);
        let boas: Vec<&Posicao> = l.iter().flatten().collect();
        if boas.is_empty() {
            return Volta::default();
        }
        let (mut lo, mut hi) = ((f64::MAX, 0usize), (f64::MIN, 0usize));
        for (i, p) in l.iter().enumerate() {
            if let Some(p) = p {
                if p.saida < lo.0 {
                    lo = (p.saida, i);
                }
                if p.saida > hi.0 {
                    hi = (p.saida, i);
                }
            }
        }
        let inteira = boas.len() == n;
        // a saída também deu a volta: a última posição não voltou para perto da primeira
        let deu_volta = inteira && (boas[n - 1].saida - boas[0].saida).abs() > std::f64::consts::PI;
        let ida = (hi.1 + n - lo.1) % n;
        let (x, y) = (ida.max(n - ida) as f64, ida.min(n - ida).max(1) as f64);
        Volta {
            inteira,
            fecha: boas.len() as f64 / n as f64,
            curso: if deu_volta { std::f64::consts::TAU } else { hi.0 - lo.0 },
            transmissao_min: boas.iter().map(|p| p.transmissao).fold(f64::MAX, f64::min),
            razao_tempo: if inteira && !deu_volta { x / y } else { 1. },
            razao_max: boas.iter().map(|p| p.razao.abs()).fold(0., f64::max),
        }
    }

    /// O lado do acoplador (`false` ou `true`) que transmite melhor.
    pub fn melhor_ramo(&self) -> bool {
        let t = |r| self.volta(r, 180).transmissao_min;
        t(true) > t(false)
    }
}

/// Barras que levam a saída a três ângulos quando a entrada está em outros três (rad), com a base `d`.
/// É exata nesses três; entre eles, confira o erro com [`Quatro::em`]. `None` se nenhuma barra serve.
pub fn por_tres_posicoes(entrada: [f64; 3], saida: [f64; 3], d: f64) -> Option<([f64; 4], bool)> {
    // Freudenstein: K1 cos φ − K2 cos θ + K3 = cos(θ − φ)
    let l: Vec<[f64; 4]> = (0..3).map(|i| [saida[i].cos(), -entrada[i].cos(), 1., (entrada[i] - saida[i]).cos()]).collect();
    let det = |c: [usize; 3]| dot([l[0][c[0]], l[0][c[1]], l[0][c[2]]], cross([l[1][c[0]], l[1][c[1]], l[1][c[2]]], [l[2][c[0]], l[2][c[1]], l[2][c[2]]]));
    let m = det([0, 1, 2]);
    if m.abs() < 1e-12 {
        return None;
    }
    let (k1, k2, k3) = (det([3, 1, 2]) / m, det([0, 3, 2]) / m, det([0, 1, 3]) / m);
    let (a, c) = (d / k1, d / k2);
    let b2 = a * a + c * c + d * d - 2. * a * c * k3;
    // barra negativa seria a mesma, virada de 180°: os ângulos pedidos não valeriam para a peça desenhada
    if !(a > 0. && c > 0. && b2 > 0.) || !(a + c).is_finite() {
        return None;
    }
    let l = [a, b2.sqrt(), c, d];
    let q = Quatro::plano(l);
    let perto = |ramo| (0..3).all(|i| q.em(entrada[i], ramo).is_some_and(|p| (p.saida - saida[i]).sin().abs() < 1e-6 && (p.saida - saida[i]).cos() > 0.));
    [false, true].into_iter().find(|r| perto(*r)).map(|r| (l, r))
}

/// Sorteio simples e repetível (xorshift): a mesma semente dá a mesma tabela.
pub struct Sorteio(u64);

impl Sorteio {
    pub fn novo(semente: u64) -> Self {
        Sorteio(semente.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    /// De 0 a 1.
    pub fn sortear(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn entre(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.sortear()
    }
}

/// Média, desvio e extremos de uma lista.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Medida {
    pub media: f64,
    pub desvio: f64,
    pub min: f64,
    pub max: f64,
}

pub fn medida(v: &[f64]) -> Medida {
    if v.is_empty() {
        return Medida::default();
    }
    let media = v.iter().sum::<f64>() / v.len() as f64;
    let desvio = (v.iter().map(|x| (x - media).powi(2)).sum::<f64>() / (v.len() as f64 - 1.).max(1.)).sqrt();
    Medida { media, desvio, min: v.iter().copied().fold(f64::MAX, f64::min), max: v.iter().copied().fold(f64::MIN, f64::max) }
}

/// O que a pessoa quer do mecanismo. Comprimentos em relação à base.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pedido {
    /// amplitude da saída (rad); `None` aceita qualquer uma
    pub curso: Option<f64>,
    /// ida mais lenta que a volta: 1 é igual
    pub razao_tempo: Option<f64>,
    /// menor ângulo de transmissão aceito (rad)
    pub transmissao: f64,
    /// faixa de cada barra, em múltiplos da base
    pub faixa: (f64, f64),
    /// ângulo entre os eixos (rad) e afastamentos em relação à base; zero é o plano
    pub torcao: f64,
    pub s2: f64,
    pub s4: f64,
}

impl Default for Pedido {
    fn default() -> Self {
        Pedido { curso: None, razao_tempo: None, transmissao: 40f64.to_radians(), faixa: (0.1, 2.), torcao: 0., s2: 0., s4: 0. }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Proposta {
    /// manivela, acoplador e balancim, com a base igual a 1
    pub barras: [f64; 3],
    pub ramo: bool,
    pub volta: Volta,
    /// distância do pedido; menor é melhor
    pub nota: f64,
}

/// O resultado de sortear muitas proporções.
#[derive(Clone, Debug, Default)]
pub struct Estatistica {
    pub sorteadas: usize,
    /// quantas de cada classe (só no plano)
    pub classes: Vec<(Classe, usize)>,
    /// quantas fecham em alguma posição, dão a volta inteira e, além disso, passam na transmissão
    pub fecham: usize,
    pub inteiras: usize,
    pub boas: usize,
    /// das que dão a volta inteira: curso da saída (só das que vão e voltam) e menor transmissão, em graus
    pub curso: Medida,
    pub transmissao: Medida,
    /// contagem do curso das inteiras a cada 15°, de 0 a 180°
    pub histograma: [usize; 12],
    pub propostas: Vec<Proposta>,
}

/// Sorteia `n` proporções, conta o que cada uma faz e guarda as `quantas` que mais se aproximam do pedido.
pub fn sortear(p: &Pedido, n: usize, quantas: usize, semente: u64) -> Estatistica {
    let mut s = Sorteio::novo(semente);
    let mut e = Estatistica { sorteadas: n, classes: Classe::TODAS.map(|c| (c, 0)).to_vec(), ..Default::default() };
    let (mut cursos, mut trans) = (vec![], vec![]);
    let plano = p.torcao == 0. && p.s2 == p.s4;
    let avaliar = |b: [f64; 3]| {
        let q = Quatro::espacial([b[0], b[1], b[2], 1.], p.torcao, p.s2, p.s4);
        let v = [q.volta(false, 72), q.volta(true, 72)];
        let ramo = v[1].fecha * 10. + v[1].transmissao_min > v[0].fecha * 10. + v[0].transmissao_min;
        (ramo, v[usize::from(ramo)])
    };
    let nota = |v: &Volta| {
        p.curso.map_or(0., |c| ((v.curso - c) / c.max(0.1)).powi(2))
            + p.razao_tempo.map_or(0., |r| ((v.razao_tempo - r) / r).powi(2))
            // transmissão melhor desempata; abaixo da pedida pesa muito
            + 0.02 * (std::f64::consts::FRAC_PI_2 - v.transmissao_min)
            + 20. * (p.transmissao - v.transmissao_min).max(0.)
            + if v.inteira { 0. } else { 10. }
    };
    for _ in 0..n {
        let b = [0; 3].map(|_| s.entre(p.faixa.0, p.faixa.1));
        if plano {
            let c = classe([b[0], b[1], b[2], 1.]);
            e.classes.iter_mut().filter(|x| x.0 == c).for_each(|x| x.1 += 1);
        }
        let (ramo, v) = avaliar(b);
        if v.fecha == 0. {
            continue;
        }
        e.fecham += 1;
        if !v.inteira {
            continue;
        }
        e.inteiras += 1;
        e.boas += usize::from(v.transmissao_min >= p.transmissao);
        // saída que também dá voltas não tem curso: entrar na média com 360° só confundiria
        if v.curso < std::f64::consts::TAU {
            cursos.push(v.curso.to_degrees());
            e.histograma[((v.curso.to_degrees() / 15.) as usize).min(11)] += 1;
        }
        trans.push(v.transmissao_min.to_degrees());
        e.propostas.push(Proposta { barras: b, ramo, volta: v, nota: nota(&v) });
    }
    (e.curso, e.transmissao) = (medida(&cursos), medida(&trans));
    e.propostas.sort_by(|a, b| a.nota.total_cmp(&b.nota));
    // variadas: duas quase iguais não ajudam a escolher
    let mut escolhidas: Vec<Proposta> = vec![];
    for c in &e.propostas {
        if escolhidas.iter().all(|x| (0..3).map(|i| (x.barras[i] - c.barras[i]).abs()).fold(0., f64::max) > 0.05) {
            escolhidas.push(*c);
            if escolhidas.len() == quantas {
                break;
            }
        }
    }
    // cada uma anda um pouco em volta até não melhorar mais
    for c in &mut escolhidas {
        let mut passo = 0.05;
        while passo > 2e-4 {
            let mut melhorou = false;
            for i in 0..3 {
                for d in [-passo, passo] {
                    let mut b = c.barras;
                    b[i] = (b[i] + d).clamp(p.faixa.0, p.faixa.1);
                    let (ramo, v) = avaliar(b);
                    if nota(&v) < c.nota {
                        *c = Proposta { barras: b, ramo, volta: v, nota: nota(&v) };
                        melhorou = true;
                    }
                }
            }
            if !melhorou {
                passo /= 2.;
            }
        }
    }
    escolhidas.sort_by(|a, b| a.nota.total_cmp(&b.nota));
    e.propostas = escolhidas;
    e
}

/// Erro da saída (graus) quando cada barra sai da fábrica com uma diferença de até `tol` (mm): o maior da
/// volta em cada sorteio.
pub fn tolerancia(l: [f64; 4], ramo: bool, tol: f64, n: usize, semente: u64) -> Medida {
    let mut s = Sorteio::novo(semente);
    let certo = Quatro::plano(l).curva(ramo, 72);
    let v: Vec<f64> = (0..n)
        .map(|_| {
            let q = Quatro::plano(l.map(|x| x + s.entre(-tol, tol)));
            certo.iter().flatten().filter_map(|p| Some((q.em(p.entrada, ramo)?.saida - p.saida).sin().asin().abs().to_degrees())).fold(0., f64::max)
        })
        .collect();
    medida(&v)
}

/// Cinco barras no plano: duas manivelas nos lados e a ponta comum, que vai aonde as duas mandarem (dois
/// graus de liberdade). Comprimentos: manivela 1, barra 1, barra 2, manivela 2 e base.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cinco(pub [f64; 5]);

impl Cinco {
    /// Ponta comum com as manivelas em `t1` e `t2` (rad); `None` se as barras não se alcançam.
    pub fn ponta(&self, t1: f64, t2: f64, ramo: bool) -> Option<[f64; 2]> {
        let [a, b, c, e, d] = self.0;
        let (p, q) = ([a * t1.cos(), a * t1.sin()], [d + e * t2.cos(), e * t2.sin()]);
        let v = [q[0] - p[0], q[1] - p[1]];
        let l = v[0].hypot(v[1]);
        if l > b + c || l < (b - c).abs() || l < 1e-12 {
            return None;
        }
        let x = (b * b - c * c + l * l) / (2. * l);
        let y = (b * b - x * x).max(0.).sqrt() * if ramo { 1. } else { -1. };
        Some([p[0] + (v[0] * x - v[1] * y) / l, p[1] + (v[1] * x + v[0] * y) / l])
    }
    /// Fração das combinações das duas manivelas em que o mecanismo fecha.
    pub fn alcance(&self, n: usize) -> f64 {
        let a = |i: usize| i as f64 * std::f64::consts::TAU / n as f64;
        (0..n * n).filter(|k| self.ponta(a(k / n), a(k % n), true).is_some()).count() as f64 / (n * n) as f64
    }
}

/// Eixo perpendicular qualquer, para desenhar.
pub fn de_lado(u: V3) -> V3 {
    unit(cross(u, if u[0].abs() < 0.8 { [1., 0., 0.] } else { [0., 1., 0.] }))
}

#[cfg(test)]
#[path = "barras4_tests.rs"]
mod tests;
