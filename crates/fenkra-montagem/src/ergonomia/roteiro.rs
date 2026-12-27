// SPDX-License-Identifier: LGPL-2.1-or-later
//! Roteiro do manequim (B676, ADR 0169): uma lista de ações vira movimento, com o pé preso onde pisou, a mão
//! presa onde segura e o peso do corpo em cima do apoio.
//!
//! As ações escrevem **canais** no tempo: onde cada pé pisa, para onde vai o centro de massa, para que lado o
//! corpo olha, quanto o tronco inclina e o que cada mão segura. Depois, 30 vezes por segundo, a postura sai
//! dos canais por conta direta ([`super::apoio`]): o quadril fica na altura que as duas pernas alcançam e anda
//! até o centro de massa cair no lugar pedido. Nada é procurado por tentativa entre quadros, então o pé não
//! escorrega e a mão não solta.
//!
//! O ritmo, o balanço do corpo e o tempo de cada passo são figura, não medida de marcha.

use super::animacao::{Animacao, Marca, Quadro, Trilha};
use super::apoio::{alcance_do_braco, braco, centro_de_massa, folga_do_apoio, junta_do_quadril, mais, no_rumo, perna, perna_que_cabe, segmentos_da_perna, uni, vezes, volta_curta, Braco, Pegada, Perna, NA_PONTA};
use super::corpo::{self, em, giro, raio_joelho, sinal, Apoio, Postura, BRACO, DIR, ESQ, GDL, N, PERNA, PESCOCO, TRONCO};
use super::medidas::Medidas;
use super::Lugar;
use crate::kin::Grau;
use crate::{dot, norm, sub, Placement, V3};
use fenkra_core::Id;

/// Quadros por segundo da conta.
pub const TAXA: f64 = 30.;
/// Sequência mais longa que isto é erro de roteiro, não trabalho de verdade.
const DURACAO_MAX: f64 = 600.;
const LADOS: [usize; 2] = [ESQ, DIR];

/// Degraus de baixo para cima, pelo meio de cada piso, e onde os dois pés chegam lá em cima.
#[derive(Clone, PartialEq, Debug)]
pub struct Escada {
    pub degraus: Vec<V3>,
    pub chegada: V3,
    /// altura do chão de onde a escada sai
    pub chao: f64,
    /// medida do degrau no sentido de quem sobe
    pub profundidade: f64,
    /// linha do corrimão à esquerda e à direita de quem sobe
    pub corrimao: [Option<[V3; 2]>; 2],
}

/// Porta, gaveta ou tampa levada pela mão: o ponto da pegada para cada valor da junta.
#[derive(Clone, PartialEq, Debug)]
pub struct Passagem {
    pub junta: Id,
    pub grau: Grau,
    /// valor da junta e ponto da pegada no mundo, do começo ao fim do curso
    pub pontos: Vec<(f64, V3)>,
    pub mao: usize,
    /// segundos que a peça leva, no mínimo
    pub tempo: f64,
    /// pontos do piso por onde a pessoa anda enquanto leva a peça
    pub caminho: Vec<[f64; 2]>,
    /// para que lado ela olha no fim
    pub giro: Option<f64>,
    /// trinco solto antes: junta, grau, valor parado e valor solto
    pub trinco: Option<(Id, Grau, f64, f64)>,
    /// tira a mão no fim; senão continua segurando até outra ação soltar
    pub soltar: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Acao {
    /// Anda até o ponto do piso. Com `sem_virar`, vai de lado ou de costas, olhando para onde já olhava.
    Andar { ate: [f64; 2], giro: Option<f64>, sem_virar: bool },
    Virar { giro: f64 },
    Subir(Escada),
    /// `de_frente` desce olhando para baixo; senão, de costas, olhando para os degraus.
    Descer { escada: Escada, de_frente: bool },
    Passar(Passagem),
    /// A peça se move sozinha a partir de agora: pontos de tempo e valor da junta.
    MoverSozinha { junta: Id, grau: Grau, curva: Vec<(f64, f64)> },
    /// Põe as mãos nos pontos e fica: apoiar no guarda-corpo, segurar uma peça, alcançar um botão.
    Maos { pontos: [Option<V3>; 2], tempo: f64, tronco: f64 },
    Agachar { tempo: f64, pontos: [Option<V3>; 2] },
    /// Um joelho no chão e o outro pé à frente.
    Ajoelhar { tempo: f64, joelho: usize, pontos: [Option<V3>; 2] },
    Inclinar { graus: f64, tempo: f64 },
    Esperar { tempo: f64 },
}

/// Uma ação com o nome que aparece no relatório.
#[derive(Clone, PartialEq, Debug)]
pub struct Etapa {
    pub nome: String,
    pub acao: Acao,
}

/// O pé num instante.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pisada {
    pub pegada: Pegada,
    pub plantado: bool,
}

/// O corpo num instante, com o que a conta sabe dele.
#[derive(Clone, Debug)]
pub struct Instante {
    pub t: f64,
    pub postura: Postura,
    pub lugar: Lugar,
    /// índice em [`Movimento::marcas`]
    pub etapa: usize,
    pub pes: [Pisada; 2],
    /// ponto que cada mão segura, enquanto segura
    pub maos: [Option<V3>; 2],
    /// a mão segura, ou está indo ou voltando de segurar
    pub mao_ocupada: [bool; 2],
    /// distância da mão ao ponto que ela devia segurar (mm)
    pub erro_mao: [f64; 2],
    /// distância da ponta do pé ao lugar em que ela devia estar (mm)
    pub erro_pe: [f64; 2],
    /// joelho encostado no chão
    pub joelho: Option<usize>,
    pub centro: V3,
    /// folga do peso até a borda do apoio (mm); negativa, o corpo cairia se parasse assim
    pub equilibrio: Option<f64>,
    /// andando ou virando: o corpo se equilibra pelo passo seguinte, e a folga não se cobra
    pub andando: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Movimento {
    pub instantes: Vec<Instante>,
    pub marcas: Vec<Marca>,
    pub trilhas: Vec<Trilha>,
}

// ------------------------------------------------------------------ canais

/// Valores no tempo por chaves, ligados por uma cúbica que não passa do ponto: entre duas chaves iguais, fica
/// parada, e a velocidade não dá tranco.
#[derive(Clone, Debug)]
struct Canal<const K: usize> {
    k: Vec<(f64, [f64; K])>,
}

impl<const K: usize> Canal<K> {
    fn novo(v: [f64; K]) -> Self {
        Canal { k: vec![(0., v)] }
    }

    fn ultimo(&self) -> [f64; K] {
        self.k[self.k.len() - 1].1
    }

    /// Acrescenta uma chave. Chave mais tarde que ela sai: quem escreve por último manda.
    fn por(&mut self, t: f64, v: [f64; K]) {
        while self.k.len() > 1 && self.k[self.k.len() - 1].0 > t - 1e-6 {
            self.k.pop();
        }
        let n = self.k.len() - 1;
        if self.k[n].0 > t - 1e-6 {
            self.k[n].1 = v;
        } else {
            self.k.push((t, v));
        }
    }

    /// Repete o último valor: dali para trás nada muda.
    fn segura(&mut self, t: f64) {
        let v = self.ultimo();
        if t > self.k[self.k.len() - 1].0 {
            self.por(t, v);
        }
    }

    fn inclinacao(&self, j: usize, c: usize) -> f64 {
        if j == 0 || j + 1 >= self.k.len() {
            return 0.;
        }
        let (a, b, d) = (&self.k[j - 1], &self.k[j], &self.k[j + 1]);
        let (h0, h1) = (b.0 - a.0, d.0 - b.0);
        let (d0, d1) = ((b.1[c] - a.1[c]) / h0, (d.1[c] - b.1[c]) / h1);
        if d0 * d1 <= 0. {
            return 0.;
        }
        let (w0, w1) = (2. * h1 + h0, h1 + 2. * h0);
        (w0 + w1) / (w0 / d0 + w1 / d1)
    }

    fn em(&self, t: f64) -> [f64; K] {
        let i = self.k.partition_point(|x| x.0 <= t);
        if i == 0 {
            return self.k[0].1;
        }
        if i == self.k.len() {
            return self.ultimo();
        }
        let ((t0, a), (t1, b)) = (self.k[i - 1], self.k[i]);
        let h = t1 - t0;
        let u = (t - t0) / h;
        let mut v = a;
        for c in 0..K {
            let (m0, m1) = (self.inclinacao(i - 1, c), self.inclinacao(i, c));
            v[c] = a[c] * (1. + 2. * u) * (1. - u).powi(2) + m0 * h * u * (1. - u).powi(2) + b[c] * u * u * (3. - 2. * u) + m1 * h * u * u * (u - 1.);
        }
        v
    }
}

fn suave(u: f64) -> f64 {
    let x = u.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

// ------------------------------------------------------------------ gerador

#[derive(Clone, Copy, PartialEq)]
enum Jeito {
    Chao,
    Sobe,
    Desce,
}

#[derive(Clone, Copy)]
struct Passo {
    t0: f64,
    t1: f64,
    de: Pegada,
    para: Pegada,
    jeito: Jeito,
}

#[derive(Clone)]
enum Alvo {
    Ponto(V3),
    /// a mão corre pela linha junto com o ombro, `frente` mm adiante dele
    Corrimao { a: V3, b: V3, frente: f64 },
    /// ponto de uma peça levada por uma trilha
    Peca { trilha: usize, pontos: Vec<(f64, V3)> },
}

/// A mão no alvo de `t0` a `t1`; antes e depois ela vai e volta.
#[derive(Clone)]
struct Pega {
    t0: f64,
    t1: f64,
    alvo: Alvo,
    /// quanto a mão já estava para trás do lugar natural ao soltar o tubo (mm)
    atras: f64,
}

/// A mão no corrimão, em mm a partir do começo da linha.
struct NoTubo {
    u: V3,
    /// sentido da linha para a frente da pessoa
    anda: f64,
    /// lugar natural, sem as pontas do tubo
    livre: f64,
    k: f64,
}

impl NoTubo {
    fn atras(&self) -> f64 {
        (self.livre - self.k) * self.anda
    }
}

const IDA: f64 = 0.65;
const VOLTA: f64 = 0.5;
/// Folga entre a mão e a ponta do corrimão, para o antebraço passar antes do montante (mm).
const PONTA_DO_TUBO: f64 = 150.;
/// Quanto a mão fica para trás na ponta do tubo antes de soltar (mm).
const ATRAS: f64 = 20.;
/// Diferença entre o quanto a mão ficou para trás e o presumido que pede contar de novo (mm).
const ATRAS_MUDOU: f64 = 5.;
/// Cotovelo mais dobrado de quem corre a mão no corrimão. Tubo que passa rente ao ombro é pego mais adiante.
const COTOVELO_NO_TUBO: f64 = 115.;
/// Erro da mão a partir do qual ela não está segurando (mm).
const MAO_SOLTA: f64 = 0.5;
/// Raio do corrimão comum de 42,4 mm: o roteiro só conhece a linha do meio dele (mm).
const RAIO_DO_TUBO: f64 = 21.2;
/// Do meio da escada ao meio do pé (mm). Quem sobe pisa perto da linha do meio; com os pés abertos como parado, o
/// corpo balança quase 90 mm para cada lado e o braço bate no montante.
const MEIA_NO_DEGRAU: f64 = 55.;
/// Quanto o cotovelo vira para a frente do corpo ao segurar o corrimão (graus). Solto, ele abre para fora e o
/// braço atravessaria o próprio tubo, que passa a poucos centímetros do ombro.
const COTOVELO_DENTRO: f64 = 70.;
/// Cotovelo que anda mais que isto de um quadro para o outro, com a mão parada no tubo, está dando a volta no
/// limite do ombro (mm). Ninguém segura assim: solta e segue.
const COTOVELO_SALTA: f64 = 45.;
/// O mesmo com a mão no ar, a caminho do tubo ou voltando dele (mm).
const COTOVELO_NO_AR: f64 = 60.;
/// Pegada mais curta que isto não ajuda ninguém (s).
const PEGA_CURTA: f64 = 0.6;
/// Braços soltos: flexão, abertura, giro e cotovelo, dos dois lados.
const SOLTO: [f64; 8] = [0., 6., 0., 12., 0., 6., 0., 12.];
/// Joelho de quem está de pé: quase reto.
const JOELHO_RETO: f64 = 4.;
/// Calcanhar levantado de quem se ajoelha na ponta do pé.
const PE_AJOELHADO: f64 = 105.;
const DE_PE_OLHA: f64 = 5.;

struct Gerador<'a> {
    m: &'a Medidas,
    t: f64,
    giro: f64,
    /// meio entre os dois pés, no chão
    centro: V3,
    /// distância do meio do corpo ao meio de cada pé
    meia: f64,
    pes: [Pegada; 2],
    passos: [Vec<Passo>; 2],
    massa: Canal<2>,
    rumo: Canal<1>,
    tronco: Canal<3>,
    olhar: Canal<1>,
    joelho: Canal<1>,
    ajoelha: Canal<1>,
    balanco: Canal<1>,
    soltos: Canal<8>,
    /// qual joelho desce, a cada vez que alguém se ajoelha
    joelhos: Vec<(f64, usize)>,
    maos: [Vec<Pega>; 2],
    andando: Vec<(f64, f64)>,
    marcas: Vec<Marca>,
    trilhas: Vec<Trilha>,
}

impl<'a> Gerador<'a> {
    fn novo(m: &'a Medidas, lugar: &Lugar) -> Self {
        let meia = m.largura_quadril / 4. + 8.;
        let pes = LADOS.map(|l| pegada_do_lado(m, meia, l, lugar.pos, lugar.giro));
        let c = vezes(mais(pes[0].meio(), pes[1].meio()), 0.5);
        Gerador {
            m,
            t: 0.,
            giro: lugar.giro,
            centro: lugar.pos,
            meia,
            pes,
            passos: pes.map(|p| vec![Passo { t0: 0., t1: 0., de: p, para: p, jeito: Jeito::Chao }]),
            massa: Canal::novo([c[0], c[1]]),
            rumo: Canal::novo([lugar.giro]),
            tronco: Canal::novo([0.; 3]),
            olhar: Canal::novo([DE_PE_OLHA]),
            joelho: Canal::novo([JOELHO_RETO]),
            ajoelha: Canal::novo([0.]),
            balanco: Canal::novo([0.]),
            soltos: Canal::novo(SOLTO),
            joelhos: vec![],
            maos: [vec![], vec![]],
            andando: vec![],
            marcas: vec![],
            trilhas: vec![],
        }
    }

    fn pegada(&self, lado: usize, centro: V3, giro: f64) -> Pegada {
        pegada_do_lado(self.m, self.meia, lado, centro, giro)
    }

    fn pisar(&mut self, lado: usize, para: Pegada, t0: f64, t1: f64, jeito: Jeito) {
        self.passos[lado].push(Passo { t0, t1, de: self.pes[lado], para, jeito });
        self.pes[lado] = para;
    }

    /// Leva o peso para perto do pé `lado`: 0 é o meio dos dois, 1 é em cima dele.
    fn pesar(&mut self, t: f64, parte: f64, lado: usize) {
        let (a, b) = (self.pes[lado].meio(), self.pes[1 - lado].meio());
        let meio = vezes(mais(a, b), 0.5);
        let c = mais(meio, vezes(sub(a, meio), parte));
        self.massa.por(t, [c[0], c[1]]);
    }

    /// Fecha a ação com o peso no meio dos pés.
    fn assentar(&mut self, dt: f64) {
        self.pesar(self.t + dt, 0., ESQ);
        self.t += dt;
    }

    // ---------------------------------------------------------- andar e virar

    fn andar(&mut self, ate: [f64; 2], fim: Option<f64>) {
        const PASSO: f64 = 560.;
        const VELOCIDADE: f64 = 850.;
        let c0 = self.centro;
        let d = [ate[0] - c0[0], ate[1] - c0[1], 0.];
        let longe = norm(d);
        if longe < 20. {
            if let Some(g) = fim {
                self.virar(g);
            }
            return;
        }
        let inicio = self.t;
        let g0 = self.giro;
        let vira = fim.map_or(0., |g| volta_curta(g - g0));
        let lado_do_andar = volta_curta(d[1].atan2(d[0]).to_degrees() - g0 - vira / 2.);
        let voltas = (vira.abs() / 40.).ceil();
        self.massa.segura(self.t);
        self.rumo.segura(self.t);
        if (50. ..130.).contains(&lado_do_andar.abs()) {
            // de lado: um pé abre, o outro junta, sem cruzar
            const T: f64 = 0.5;
            let n = (longe / 300.).ceil().max(voltas).max(1.) as usize;
            let abre = if lado_do_andar > 0. { ESQ } else { DIR };
            for i in 1..=n {
                let k = i as f64 / n as f64;
                let (c, g) = (mais(c0, vezes(d, k)), g0 + vira * k);
                for l in [abre, 1 - abre] {
                    self.pesar(self.t + 0.12, 0.45, 1 - l);
                    self.pisar(l, self.pegada(l, c, g), self.t + 0.1, self.t + T - 0.05, Jeito::Chao);
                    self.pesar(self.t + T - 0.1, 0.45, 1 - l);
                    self.t += T;
                }
                self.rumo.por(self.t - T, [g]);
            }
        } else {
            let costas = lado_do_andar.abs() >= 130.;
            let (passo, v) = if costas { (400., 550.) } else { (PASSO, VELOCIDADE) };
            let n = (longe / passo).ceil().max(voltas).max(1.) as usize;
            let dt = (longe / n as f64 / v).max(0.45);
            self.balanco.segura(self.t);
            for i in 0..=n {
                let l = i % 2;
                let k = if i + 1 >= n { 1. } else { (i + 1) as f64 / n as f64 };
                let novo = self.pegada(l, mais(c0, vezes(d, k)), g0 + vira * k);
                // no meio do passo o peso vai junto do pé de apoio, sem chegar em cima dele
                let meio = if i < n { (i as f64 + 0.5) / n as f64 } else { 1. };
                let c = mais(c0, vezes(d, meio));
                let atravessado = no_rumo(g0 + vira * k, [0., 1., 0.]);
                let puxa = dot(sub(self.pes[1 - l].meio(), c), atravessado) * 0.4;
                let c = mais(c, vezes(atravessado, puxa));
                self.massa.por(self.t + dt * 0.55, [c[0], c[1]]);
                self.pisar(l, novo, self.t + dt * 0.12, self.t + dt * 0.98, Jeito::Chao);
                self.t += dt;
                self.rumo.por(self.t, [g0 + vira * ((i + 1) as f64 / (n + 1) as f64)]);
            }
            self.balanco.por(inicio + dt.min(0.4), [1.]);
            self.balanco.segura(self.t - dt * 0.5);
            self.balanco.por(self.t + 0.2, [0.]);
        }
        self.giro = g0 + vira;
        self.centro = [ate[0], ate[1], c0[2]];
        self.assentar(0.25);
        self.andando.push((inicio, self.t));
    }

    fn virar(&mut self, g: f64) {
        const T: f64 = 0.42;
        let d = volta_curta(g - self.giro);
        if d.abs() < 1. {
            return;
        }
        let inicio = self.t;
        let g0 = self.giro;
        let n = (d.abs() / 40.).ceil() as usize;
        // o pé de dentro da curva abre primeiro
        let abre = if d > 0. { ESQ } else { DIR };
        self.massa.segura(self.t);
        self.rumo.segura(self.t);
        for i in 1..=n {
            let gi = g0 + d * i as f64 / n as f64;
            for l in [abre, 1 - abre] {
                self.pesar(self.t + 0.1, 0.45, 1 - l);
                self.pisar(l, self.pegada(l, self.centro, gi), self.t + 0.06, self.t + T - 0.03, Jeito::Chao);
                self.pesar(self.t + T - 0.06, 0.45, 1 - l);
                self.t += T;
            }
            self.rumo.por(self.t - T * 0.5, [gi]);
        }
        self.giro = g0 + d;
        self.assentar(0.2);
        self.andando.push((inicio, self.t));
    }

    /// Vira para o destino quando ele fica longe, anda e vira para o lado pedido.
    fn ir(&mut self, ate: [f64; 2], fim: Option<f64>) {
        let (dx, dy) = (ate[0] - self.centro[0], ate[1] - self.centro[1]);
        if dx.hypot(dy) > 650. {
            self.virar(dy.atan2(dx).to_degrees());
        }
        self.andar(ate, None);
        if let Some(g) = fim {
            self.virar(g);
        }
    }

    // ---------------------------------------------------------- escada

    fn escada(&mut self, e: &Escada, sobe: bool, de_frente: bool) -> Result<(), String> {
        const T: f64 = 1.15;
        let Some(primeiro) = e.degraus.first() else { return Err("A escada precisa de pelo menos um degrau.".into()) };
        let d = sub(e.chegada, *primeiro);
        if d[0].hypot(d[1]) < 1. {
            return Err("A chegada da escada fica em cima do primeiro degrau: confira a ordem, de baixo para cima.".into());
        }
        if e.profundidade < 60. {
            return Err("A profundidade do degrau precisa ter 60 mm ou mais para caber a ponta do pé.".into());
        }
        let acima = d[1].atan2(d[0]).to_degrees();
        let base = mais([primeiro[0], primeiro[1], e.chao], no_rumo(acima, [-(e.profundidade / 2. + self.m.pe / 2. + 25.), 0., 0.]));
        let (inicio, g) = if sobe { (base, acima) } else { (e.chegada, if de_frente { acima + 180. } else { acima }) };
        self.ir([inicio[0], inicio[1]], Some(g));
        self.centro[2] = inicio[2];
        let mut pisos: Vec<V3> = e.degraus.clone();
        if sobe {
            pisos.push(e.chegada);
        } else {
            pisos.reverse();
            pisos.push(base);
        }
        let g = self.giro;
        let desce_de_frente = !sobe && de_frente;
        // descendo, o caminho do pé é o da subida ao contrário: recua antes de baixar
        let jeito = if sobe { Jeito::Sobe } else { Jeito::Desce };
        let t0 = self.t;
        self.massa.segura(t0);
        self.tronco.segura(t0);
        self.olhar.segura(t0);
        self.tronco.por(t0 + 0.6, [if desce_de_frente { 4. } else { 9. }, 0., 0.]);
        self.olhar.por(t0 + 0.6, [32.]);
        let n = pisos.len();
        for i in 0..=n {
            let l = i % 2;
            let j = i.min(n - 1);
            let novo = if j == n - 1 {
                self.pegada(l, pisos[j], g)
            } else {
                // a ponta fica 15 mm antes do fim do piso; o que passa do outro lado não apoia
                let ponta = mais(pisos[j], no_rumo(g, [e.profundidade / 2. - 15., sinal(l) * MEIA_NO_DEGRAU.min(self.meia), 0.]));
                Pegada { ponta, rumo: g, erguido: 0., apoiado: self.m.pe.min(e.profundidade - 15.) }
            };
            self.pesar(self.t + 0.3 * T, 0.8, 1 - l);
            self.pisar(l, novo, self.t + 0.3 * T, self.t + 0.95 * T, jeito);
            self.pesar(self.t + 0.88 * T, 0.8, 1 - l);
            self.t += T;
        }
        self.centro = pisos[n - 1];
        self.assentar(0.3);
        self.tronco.segura(self.t);
        self.olhar.segura(self.t);
        self.tronco.por(self.t + 0.25, [0.; 3]);
        self.olhar.por(self.t + 0.25, [DE_PE_OLHA]);
        for l in LADOS {
            // virado para baixo, a mão esquerda cai no corrimão que era da direita
            if let Some([a, b]) = e.corrimao[if desce_de_frente { 1 - l } else { l }] {
                let frente = if sobe || desce_de_frente { 60. } else { 130. };
                self.correr_a_mao(l, (t0 - 0.4).max(0.), self.t, a, b, frente);
            }
        }
        Ok(())
    }

    /// A mão no corrimão enquanto ele está ao lado do corpo.
    fn correr_a_mao(&mut self, lado: usize, t0: f64, t1: f64, a: V3, b: V3, frente: f64) {
        /// quanto a mão espera adiante, na ponta do tubo (mm)
        const ADIANTE: f64 = 280.;
        let longe = norm(sub(b, a));
        if longe < 2.5 * PONTA_DO_TUBO {
            return;
        }
        let ao_lado: Vec<f64> = (0..=((t1 - t0) * TAXA) as usize)
            .map(|i| t0 + i as f64 / TAXA)
            .filter(|t| {
                let c = self.massa.em(*t);
                let k = na_linha(a, b, [c[0], c[1], 0.], self.rumo.em(*t)[0], frente);
                // quem olha para o começo da linha tem esse começo adiante, e não atrás
                let (comeco, fim) = if dot(sub(b, a), no_rumo(self.rumo.em(*t)[0], [1., 0., 0.])) >= 0. { (ADIANTE, ATRAS) } else { (ATRAS, ADIANTE) };
                (PONTA_DO_TUBO - comeco..=longe - PONTA_DO_TUBO + fim).contains(&k)
            })
            .collect();
        if let (Some(x), Some(y)) = (ao_lado.first(), ao_lado.last()) {
            if y - x > 0.3 {
                self.maos[lado].push(Pega { t0: *x, t1: *y, alvo: Alvo::Corrimao { a, b, frente }, atras: ATRAS });
            }
        }
    }

    // ---------------------------------------------------------- peças que se movem

    fn trilha(&mut self, junta: Id, grau: Grau) -> usize {
        self.trilhas.iter().position(|x| x.junta == junta && x.grau == grau).unwrap_or_else(|| {
            self.trilhas.push(Trilha { junta, grau, pontos: vec![] });
            self.trilhas.len() - 1
        })
    }

    fn levar(&mut self, i: usize, t0: f64, t1: f64, de: f64, ate: f64) {
        let n = ((t1 - t0) * TAXA).ceil().max(1.) as usize;
        self.trilhas[i].juntar((0..=n).map(|k| {
            let u = k as f64 / n as f64;
            (t0 + (t1 - t0) * u, de + (ate - de) * suave(u))
        }));
    }

    fn passar(&mut self, p: &Passagem) -> Result<(), String> {
        let (Some(primeiro), Some(ultimo)) = (p.pontos.first(), p.pontos.last()) else { return Err("A peça levada pela mão ficou sem curso.".into()) };
        let i = self.trilha(p.junta, p.grau);
        self.soltar(p.mao);
        self.t += IDA + 0.15;
        let t0 = self.t;
        self.trilhas[i].juntar([(t0, primeiro.0)]);
        if let Some((j, g, parado, solto)) = p.trinco {
            let k = self.trilha(j, g);
            self.levar(k, t0, t0 + 0.35, parado, solto);
        }
        self.t += 0.35;
        let parte = self.t;
        for (k, c) in p.caminho.iter().enumerate() {
            self.andar(*c, p.giro.filter(|_| k + 1 == p.caminho.len()));
        }
        if let (true, Some(g)) = (p.caminho.is_empty(), p.giro) {
            self.virar(g);
        }
        let chega = self.t.max(parte + p.tempo.max(0.3));
        self.levar(i, parte, chega, primeiro.0, ultimo.0);
        if let Some((j, g, parado, solto)) = p.trinco {
            let k = self.trilha(j, g);
            self.levar(k, chega, chega + 0.3, solto, parado);
        }
        self.maos[p.mao].push(Pega { t0, t1: f64::INFINITY, alvo: Alvo::Peca { trilha: i, pontos: p.pontos.clone() }, atras: 0. });
        self.t = chega + 0.3;
        if p.soltar {
            self.soltar(p.mao);
            self.t += VOLTA;
        }
        Ok(())
    }

    /// Tira a mão do que ela ainda segura.
    fn soltar(&mut self, lado: usize) {
        if let Some(u) = self.maos[lado].last_mut().filter(|u| u.t1 > self.t) {
            u.t1 = self.t;
        }
    }

    // ---------------------------------------------------------- posturas

    /// Mãos nos pontos de `t0` a `t1`, com a cabeça virada para a altura deles.
    fn por_as_maos(&mut self, pontos: &[Option<V3>; 2], t0: f64, t1: f64, altura_dos_olhos: f64) {
        for l in LADOS {
            if let Some(p) = pontos[l] {
                self.soltar_em(l, t0 - IDA);
                self.maos[l].push(Pega { t0, t1, alvo: Alvo::Ponto(p), atras: 0. });
            }
        }
        let v: Vec<V3> = pontos.iter().flatten().copied().collect();
        if let Some(p) = v.iter().copied().reduce(mais).map(|s| vezes(s, 1. / v.len() as f64)) {
            let longe = (p[0] - self.centro[0]).hypot(p[1] - self.centro[1]).max(250.);
            let baixa = (self.centro[2] + altura_dos_olhos - p[2]).atan2(longe).to_degrees().clamp(-30., 50.);
            self.olhar.segura(t0 - IDA);
            self.olhar.por(t0, [baixa]);
            self.olhar.segura(t1);
            self.olhar.por(t1 + VOLTA, [DE_PE_OLHA]);
        }
    }

    fn soltar_em(&mut self, lado: usize, t: f64) {
        if let Some(u) = self.maos[lado].last_mut().filter(|u| u.t1 > t) {
            u.t1 = t.max(u.t0);
        }
    }

    fn agachar(&mut self, tempo: f64, pontos: &[Option<V3>; 2]) {
        const DESCE: f64 = 1.4;
        let t0 = self.t;
        let (baixo, sai) = (t0 + DESCE, t0 + DESCE + tempo);
        self.joelho.segura(t0);
        self.joelho.por(baixo, [107.]);
        self.joelho.segura(sai);
        self.joelho.por(sai + DESCE, [JOELHO_RETO]);
        self.posar(t0, baixo, sai, sai + DESCE, 38., [55., 8., 10., 45.]);
        self.olhar_em(t0, baixo, sai, sai + DESCE, 35.);
        self.por_as_maos(pontos, baixo + 0.6, sai, self.m.altura_olhos * 0.6);
        self.t = sai + DESCE;
    }

    /// Olhar para baixo, em graus a partir do horizonte, mantido de `t1` a `t2`.
    fn olhar_em(&mut self, t0: f64, t1: f64, t2: f64, t3: f64, graus: f64) {
        self.olhar.segura(t0);
        self.olhar.por(t1, [graus]);
        self.olhar.segura(t2);
        self.olhar.por(t3, [DE_PE_OLHA]);
    }

    /// Tronco e braços soltos numa postura mantida.
    fn posar(&mut self, t0: f64, t1: f64, t2: f64, t3: f64, tronco: f64, b: [f64; 4]) {
        self.tronco.segura(t0);
        self.tronco.por(t1, [tronco, 0., 0.]);
        self.tronco.segura(t2);
        self.tronco.por(t3, [0.; 3]);
        self.soltos.segura(t0);
        self.soltos.por(t1, [b[0], b[1], b[2], b[3], b[0], b[1], b[2], b[3]]);
        self.soltos.segura(t2);
        self.soltos.por(t3, SOLTO);
    }

    fn ajoelhar(&mut self, tempo: f64, l: usize, pontos: &[Option<V3>; 2]) {
        const DESCE: f64 = 1.3;
        let m = self.m;
        let g = self.giro;
        let frente = 1 - l;
        let t0 = self.t;
        self.massa.segura(t0);
        self.ajoelha.segura(t0);
        let volta = self.pes[l];
        // o pé de trás pousa na ponta, a 0,42 da estatura do tornozelo da frente
        let tornozelo = mais(self.pes[frente].ponta, no_rumo(g, [-0.75 * m.pe, 0., 0.]));
        let ponta = mais(tornozelo, no_rumo(g, [-0.42 * m.estatura, sinal(l) * 2. * self.meia, 0.]));
        self.pesar(t0 + 0.35, 0.8, frente);
        self.pisar(l, Pegada { ponta, rumo: g, erguido: 38., apoiado: m.pe }, t0 + 0.35, t0 + 1., Jeito::Chao);
        // o passo é comprido: o corpo cai para trás junto com o pé, como faz quem se ajoelha
        self.pesar(t0 + 0.95, 0.15, frente);
        self.joelhos.push((t0, l));
        let (desce, baixo) = (t0 + 1., t0 + 1. + DESCE);
        self.ajoelha.segura(desce);
        // o peso fica um pouco atrás do joelho, entre ele e a ponta do pé, e para o lado do pé da frente
        let joelho = joelho_no_chao(m, &self.pes[l]);
        let c = mais(joelho, no_rumo(g, [-0.02 * m.estatura, sinal(frente) * self.meia * 0.8, 0.]));
        self.massa.por(baixo, [c[0], c[1]]);
        self.ajoelha.por(baixo, [1.]);
        let sai = baixo + tempo;
        self.massa.segura(sai);
        self.ajoelha.segura(sai);
        self.ajoelha.por(sai + DESCE, [0.]);
        self.pesar(sai + DESCE, 0.15, frente);
        self.posar(desce, baixo, sai, sai + DESCE, 8., [30., 6., 0., 70.]);
        self.olhar_em(desce, baixo, sai, sai + DESCE, 25.);
        self.por_as_maos(pontos, baixo + 0.6, sai, m.altura_olhos * 0.7);
        self.t = sai + DESCE;
        self.pisar(l, volta, self.t + 0.05, self.t + 0.8, Jeito::Chao);
        self.pesar(self.t + 0.6, 0.8, frente);
        self.t += 1.;
        self.assentar(0.3);
    }

    fn fazer(&mut self, a: &Acao) -> Result<(), String> {
        match a {
            Acao::Andar { ate, giro, sem_virar: false } => self.ir(*ate, *giro),
            Acao::Andar { ate, giro, sem_virar: true } => self.andar(*ate, *giro),
            Acao::Virar { giro } => self.virar(*giro),
            Acao::Subir(e) => self.escada(e, true, true)?,
            Acao::Descer { escada, de_frente } => self.escada(escada, false, *de_frente)?,
            Acao::Passar(p) => self.passar(p)?,
            Acao::MoverSozinha { junta, grau, curva } => {
                let i = self.trilha(*junta, *grau);
                for l in LADOS {
                    if self.maos[l].last().is_some_and(|u| matches!(u.alvo, Alvo::Peca { trilha, .. } if trilha == i)) {
                        self.soltar(l);
                    }
                }
                let t0 = self.t;
                self.trilhas[i].juntar(curva.iter().map(|(t, v)| (t0 + t, *v)));
            }
            Acao::Maos { pontos, tempo, tronco } => {
                let t0 = self.t + IDA + 0.05;
                let t1 = t0 + tempo;
                self.por_as_maos(pontos, t0, t1, self.m.altura_olhos);
                if *tronco != 0. {
                    self.tronco.segura(self.t);
                    self.tronco.por(t0, [*tronco, 0., 0.]);
                    self.tronco.segura(t1);
                    self.tronco.por(t1 + VOLTA, [0.; 3]);
                }
                self.t = t1 + VOLTA;
            }
            Acao::Agachar { tempo, pontos } => self.agachar(*tempo, pontos),
            Acao::Ajoelhar { tempo, joelho, pontos } => self.ajoelhar(*tempo, *joelho, pontos),
            Acao::Inclinar { graus, tempo } => {
                let t0 = self.t;
                self.tronco.segura(t0);
                self.tronco.por(t0 + 0.9, [*graus, 0., 0.]);
                self.tronco.segura(t0 + 0.9 + tempo);
                self.tronco.por(t0 + 1.8 + tempo, [0.; 3]);
                self.olhar_em(t0, t0 + 0.9, t0 + 0.9 + tempo, t0 + 1.8 + tempo, 0.6 * graus);
                self.t = t0 + 1.8 + tempo;
            }
            Acao::Esperar { tempo } => self.t += tempo,
        }
        Ok(())
    }

    // ---------------------------------------------------------- um instante

    fn pe_em(&self, l: usize, t: f64) -> Pisada {
        let v = &self.passos[l];
        let i = v.partition_point(|p| p.t0 <= t).saturating_sub(1);
        let p = &v[i];
        if t >= p.t1 {
            return Pisada { pegada: p.para, plantado: true };
        }
        let u = (t - p.t0) / (p.t1 - p.t0);
        let (a, b, u) = if p.jeito == Jeito::Desce { (p.para, p.de, 1. - u) } else { (p.de, p.para, u) };
        let (x, z) = match p.jeito {
            Jeito::Chao => {
                // sai depressa do chão, para não ficar para trás do corpo
                let x = 1. - (1. - suave(u)).powf(1.4);
                (x, a.ponta[2] + (b.ponta[2] - a.ponta[2]) * x + 35. * (std::f64::consts::PI * u).sin().powi(2))
            }
            _ => {
                // sobe antes de avançar, para passar por cima do nariz do degrau
                let topo = a.ponta[2].max(b.ponta[2]) + 45.;
                let z = if u < 0.6 { a.ponta[2] + (topo - a.ponta[2]) * suave(u / 0.6) } else { b.ponta[2] + (topo - b.ponta[2]) * (1. - suave((u - 0.6) / 0.4)) };
                (suave((u - 0.25) / 0.75), z)
            }
        };
        let q = mais(a.ponta, vezes(sub(b.ponta, a.ponta), x));
        let pegada = Pegada { ponta: [q[0], q[1], z], rumo: a.rumo + volta_curta(b.rumo - a.rumo) * x, erguido: a.erguido + (b.erguido - a.erguido) * x, apoiado: a.apoiado };
        Pisada { pegada, plantado: false }
    }

    /// Onde a mão corre no tubo com o ombro ali: no lugar natural, sem passar das pontas.
    fn no_corrimao(&self, alvo: &Alvo, ombro: V3, rumo: f64) -> Option<NoTubo> {
        let Alvo::Corrimao { a, b, frente } = alvo else { return None };
        let longe = norm(sub(*b, *a));
        let u = uni(sub(*b, *a));
        let anda = if dot(u, no_rumo(rumo, [1., 0., 0.])) >= 0. { 1. } else { -1. };
        // perto demais do ombro o cotovelo não dobra o bastante: a mão pega mais adiante no tubo
        let ate_o_ombro = sub(ombro, *a);
        let ao_lado = dot(ate_o_ombro, u);
        let afastado = norm(sub(ate_o_ombro, vezes(u, ao_lado)));
        let perto = perto_do_ombro(self.m);
        let cabe = ao_lado + anda * (perto * perto - afastado * afastado).max(0.).sqrt();
        let livre = anda * (na_linha(*a, *b, ombro, rumo, *frente) * anda).max(cabe * anda);
        Some(NoTubo { u, anda, livre, k: livre.clamp(PONTA_DO_TUBO, longe - PONTA_DO_TUBO) })
    }

    fn alvo_em(&self, pega: &Pega, t: f64, ombro: V3, rumo: f64) -> V3 {
        match &pega.alvo {
            Alvo::Ponto(p) => *p,
            Alvo::Corrimao { a, .. } => {
                let Some(c) = self.no_corrimao(&pega.alvo, ombro, rumo) else { return *a };
                // depois de soltar, a mão segue ao lado do corpo em vez de ficar para trás com o tubo
                let segue = if t > pega.t1 { (c.atras() - pega.atras).max(0.) } else { 0. };
                mais(*a, vezes(c.u, c.k + c.anda * segue))
            }
            Alvo::Peca { trilha, pontos } => {
                let v = self.trilhas[*trilha].valor(t).unwrap_or(pontos[0].0);
                ponto_do_curso(pontos, v)
            }
        }
    }

    /// A sequência inteira, com a mão no corrimão só enquanto o braço dá conta. Onde a conta mostra que ela não
    /// alcança o tubo, ou que ele passa rente demais ao ombro, a mão solta antes e pega de novo depois.
    fn contar_soltando(&mut self, fim: f64) -> Vec<Instante> {
        const VEZES: usize = 12;
        let mut v = self.contar(fim);
        for _ in 0..VEZES {
            if !self.soltar_antes(&v) {
                break;
            }
            v = self.contar(fim);
        }
        v
    }

    /// Corta das pegadas no corrimão os trechos em que a mão não ficou no tubo. Diz se cortou algum.
    fn soltar_antes(&mut self, v: &[Instante]) -> bool {
        let mut cortou = false;
        let bracos: Vec<_> = v.iter().map(|i| corpo::esqueleto(self.m, &i.postura).no_mundo(&i.lugar.placement())).collect();
        for l in LADOS {
            let cotovelo = |k: usize| sub(bracos[k].antebraco[l].origin, bracos[k].braco[l].origin);
            let salto = |k: usize| if k > 0 { norm(sub(cotovelo(k), cotovelo(k - 1))) } else { 0. };
            let ruim = |k: usize, alvo: &Alvo| v[k].erro_mao[l] > MAO_SOLTA || salto(k) > COTOVELO_SALTA || braco_no_tubo(self.m, &bracos[k], l, alvo);
            // solta de onde está: o alvo não pode pular quando a mão larga o tubo, na ponta ou antes dela
            let atras = |alvo: &Alvo, k: usize| self.no_corrimao(alvo, bracos[k].braco[l].origin, v[k].lugar.giro).map_or(ATRAS, |c| c.atras().max(0.));
            let mut novas = vec![];
            for u in &self.maos[l] {
                let dentro: Vec<(usize, bool)> = (0..v.len()).filter(|k| (u.t0..=u.t1).contains(&v[*k].t)).map(|k| (k, ruim(k, &u.alvo))).collect();
                if !matches!(u.alvo, Alvo::Corrimao { .. }) {
                    novas.push(u.clone());
                    continue;
                }
                if dentro.iter().all(|x| !x.1) {
                    // segura bem, mas o braço salta no caminho: pega mais tarde ou solta mais cedo
                    let vem = (0..v.len()).rev().find(|k| v[*k].t > u.t0 - IDA && v[*k].t < u.t0 && salto(*k) > COTOVELO_NO_AR);
                    let vai = (0..v.len()).find(|k| v[*k].t > u.t1 && v[*k].t < u.t1 + VOLTA && salto(*k) > COTOVELO_NO_AR);
                    let mut n = u.clone();
                    if let Some(k) = vem {
                        n.t0 = v[k].t + IDA;
                    }
                    if let Some(k) = vai {
                        n.t1 = v[k].t - VOLTA - 1. / TAXA;
                    }
                    if let Some(k) = (0..v.len()).rev().find(|k| v[*k].t <= n.t1) {
                        n.atras = atras(&n.alvo, k);
                    }
                    cortou |= vem.or(vai).is_some() || (n.atras - u.atras).abs() > ATRAS_MUDOU;
                    if vem.or(vai).is_none() || n.t1 - n.t0 >= PEGA_CURTA {
                        novas.push(n);
                    }
                    continue;
                }
                cortou = true;
                for bons in dentro.split(|x| x.1) {
                    if let (Some((i, _)), Some((k, _))) = (bons.first(), bons.last()) {
                        let (x, y) = (&v[*i], &v[*k]);
                        if y.t - x.t >= PEGA_CURTA {
                            novas.push(Pega { t0: x.t, t1: y.t, alvo: u.alvo.clone(), atras: atras(&u.alvo, *k) });
                        }
                    }
                }
            }
            self.maos[l] = novas;
        }
        cortou
    }

    /// Conta a sequência inteira. A altura do quadril, o calcanhar e a ajuda do tronco dependem da postura, e a
    /// postura depende deles suavizados no tempo: são três voltas, e mais algumas se o tronco ainda precisa se
    /// curvar, porque o quadril recua para equilibrar e leva o ombro junto.
    fn contar(&self, fim: f64) -> Vec<Instante> {
        let n = (fim * TAXA).ceil() as usize + 1;
        let mut chao: Vec<[f64; 2]> = (0..n).map(|i| self.massa.em(i as f64 / TAXA)).collect();
        let mut altura: Option<Vec<f64>> = None;
        let mut calcanhar: Option<[Vec<f64>; 2]> = None;
        let mut ajuda = vec![0.; n];
        let mut saida: Vec<Instante> = vec![];
        let mut falta_tronco = false;
        for volta in 0..10 {
            if volta >= 3 && !falta_tronco {
                break;
            }
            saida.clear();
            let (mut alto, mut ergue, mut falta) = (Vec::with_capacity(n), [vec![], vec![]], Vec::with_capacity(n));
            let mut bracos = [None; 2];
            falta_tronco = false;
            for i in 0..n {
                let q = Pedido { t: i as f64 / TAXA, altura: altura.as_ref().map(|v| v[i]), calcanhar: calcanhar.as_ref().map(|c| [c[0][i], c[1][i]]), ajuda: ajuda[i] };
                let r = self.instante(&q, &mut chao[i], &mut bracos);
                alto.push(r.altura_livre);
                ergue[0].push(r.calcanhar[0]);
                ergue[1].push(r.calcanhar[1]);
                falta.push(ajuda[i] + r.mais_tronco);
                falta_tronco |= r.mais_tronco > 0. && r.instante.erro_mao.iter().any(|e| *e > MAO_SOLTA);
                saida.push(r.instante);
            }
            // mínimo na janela e depois média: a curva suave nunca passa do que cada instante permite
            altura = Some(envelope(&alto, 0.13, f64::min));
            calcanhar = Some([envelope(&ergue[0], 0.1, f64::max), envelope(&ergue[1], 0.1, f64::max)]);
            ajuda = envelope(&falta, 0.25, f64::max);
        }
        saida
    }

    fn instante(&self, q: &Pedido, chao: &mut [f64; 2], bracos: &mut [Option<Braco>; 2]) -> Conta {
        let m = self.m;
        let t = q.t;
        let (l1, l2) = segmentos_da_perna(m);
        let rumo = self.rumo.em(t)[0];
        let mut tronco = self.tronco.em(t);
        tronco[0] = (tronco[0] + q.ajuda).clamp(GDL[TRONCO].min, GDL[TRONCO].max);
        let pes = LADOS.map(|l| self.pe_em(l, t));
        let dobra = self.joelho.em(t)[0].to_radians().cos();
        let perna_esticada = (l1 * l1 + l2 * l2 + 2. * l1 * l2 * dobra).sqrt();
        let mut pedido = self.massa.em(t);
        let desce = self.ajoelha.em(t)[0].clamp(0., 1.);
        let joelho = self.joelhos.iter().rev().find(|(x, _)| *x <= t).map(|x| x.1).filter(|_| desce > 0.);
        // parte do peso em cada pé: a de quem está no ar é zero
        let [a, b] = pes.map(|p| p.pegada.meio());
        let entre = [b[0] - a[0], b[1] - a[1]];
        let k = (((pedido[0] - a[0]) * entre[0] + (pedido[1] - a[1]) * entre[1]) / (entre[0] * entre[0] + entre[1] * entre[1]).max(1.)).clamp(0., 1.);
        let andando = self.andando.iter().any(|(a, b)| (*a..*b).contains(&t));
        // quem fica na ponta do pé leva o peso para a frente dele: o calcanhar no ar não segura ninguém
        if let Some(c) = q.calcanhar.filter(|_| !andando) {
            for (l, parte) in [(0, 1. - k), (1, k)] {
                let p = &pes[l].pegada;
                let d = sub(Pegada { erguido: c[l].max(NA_PONTA + 1.), ..*p }.meio(), p.meio());
                let w = parte * suave(c[l] / NA_PONTA);
                pedido[0] += d[0] * w;
                pedido[1] += d[1] * w;
            }
        }
        let peso = match (pes[0].plantado, pes[1].plantado) {
            (false, true) => [0., 1.],
            (true, false) => [1., 0.],
            _ => [1. - k, k],
        };
        let mut erguido = pes.map(|p| p.pegada.erguido);
        if let Some(l) = joelho {
            erguido[l] += (PE_AJOELHADO - erguido[l]) * desce;
        }
        let soltos = self.soltos.em(t);
        let balanco = self.balanco.em(t)[0];
        let mut r = Conta::vazia();
        for volta in 0..8 {
            // quadril na altura em que a perna que menos alcança ainda chega; só pé sem peso sai do chão inteiro
            let mut livre = f64::INFINITY;
            for l in LADOS {
                let solta = (35. * (1. - 2.5 * peso[l]).clamp(0., 1.)).max(erguido[l]);
                let pe = pes[l].pegada.tornozelo(m, solta);
                let junta = junta_do_quadril(m, [chao[0], chao[1], 0.], rumo, l);
                let lado = (pe[0] - junta[0]).hypot(pe[1] - junta[1]);
                livre = livre.min(pe[2] + (perna_esticada * perna_esticada - lado * lado).max(1.).sqrt());
            }
            if let Some(l) = joelho {
                let j = joelho_no_chao(m, &pes[l].pegada);
                let junta = junta_do_quadril(m, [chao[0], chao[1], 0.], rumo, l);
                let lado = (j[0] - junta[0]).hypot(j[1] - junta[1]);
                let baixo = j[2] + (l1 * l1 - lado * lado).max(1.).sqrt();
                livre += (baixo.min(livre) - livre) * desce;
            }
            let quadril = [chao[0], chao[1], q.altura.unwrap_or(livre)];
            let mut p = Postura { quadril: Some(0.), ..Default::default() };
            p.g[TRONCO..TRONCO + 3].copy_from_slice(&tronco);
            let mut calcanhar = [0.; 2];
            let mut pernas = [Perna::default(); 2];
            for l in LADOS {
                let mut x = perna_que_cabe(m, l, quadril, rumo, &pes[l].pegada, erguido[l]);
                calcanhar[l] = x.erguido;
                // o calcanhar suavizado no tempo; se o tornozelo não aceitar, um pouco mais alto costuma caber
                if let Some(c) = q.calcanhar.map(|c| c[l]).filter(|c| *c > x.erguido) {
                    let suave = [c, c + 1., c + 2., c + 3., c + 5., c + 8., (c + x.erguido) / 2.].into_iter().map(|k| perna(m, l, quadril, rumo, &pes[l].pegada, k)).find(|y| y.fora <= 0.);
                    x = suave.unwrap_or(x);
                }
                p.g[PERNA[l]..PERNA[l] + 4].copy_from_slice(&x.g);
                p.giro_perna[l] = x.giro;
                pernas[l] = x;
            }
            let no_mundo = em(quadril).then(&giro(2, rumo));
            let do_tronco = |flexao: f64| giro(2, rumo).then(&giro(1, flexao)).then(&giro(0, -tronco[1])).then(&giro(2, tronco[2]));
            let ombro = |x: &Placement, l: usize| mais(quadril, x.dir([0., sinal(l) * m.largura_ombros / 2., m.altura_ombro - m.altura_quadril]));
            let eixo = do_tronco(tronco[0]);
            let mut novos = [None; 2];
            let mut maos = [None; 2];
            let mut mais_tronco: f64 = 0.;
            for l in LADOS {
                // o braço solto balança contra a perna do mesmo lado
                let mut g = [soltos[4 * l] - balanco * 0.55 * (pernas[l].g[0] - 6.).clamp(-25., 30.), soltos[4 * l + 1], soltos[4 * l + 2], soltos[4 * l + 3] + balanco * 8.];
                for u in &self.maos[l] {
                    let w = suave((t - u.t0 + IDA) / IDA) * suave((u.t1 + VOLTA - t) / VOLTA);
                    if w <= 0. {
                        continue;
                    }
                    let o = ombro(&eixo, l);
                    let alvo = self.alvo_em(u, t, o, rumo);
                    let dentro = if matches!(u.alvo, Alvo::Corrimao { .. }) { COTOVELO_DENTRO } else { 0. };
                    let x = braco(m, l, o, &eixo, rumo, alvo, dentro, bracos[l].as_ref());
                    for (i, v) in g.iter_mut().enumerate() {
                        *v += (x.g[i] - *v) * w;
                    }
                    novos[l] = Some(x);
                    if w >= 1. {
                        maos[l] = Some(alvo);
                    }
                    // longe demais: o tronco vai junto, o menos que der
                    let chega = |a: f64| norm(sub(alvo, ombro(&do_tronco((tronco[0] + a).min(GDL[TRONCO].max)), l))) <= alcance_do_braco(m) - 4.;
                    if !chega(0.) {
                        if let Some(a) = (1..=30).map(|k| k as f64 * 2.).find(|a| chega(*a)) {
                            mais_tronco = mais_tronco.max(a * w);
                        }
                    }
                }
                p.g[BRACO[l]..BRACO[l] + 4].copy_from_slice(&g);
            }
            p.g[PESCOCO] = (self.olhar.em(t)[0] - tronco[0]).clamp(-40., 45.);
            for (i, x) in p.g.iter_mut().enumerate() {
                *x = x.clamp(GDL[i].min, GDL[i].max);
            }
            let e = corpo::esqueleto(m, &p).no_mundo(&no_mundo);
            let centro = centro_de_massa(m, &e);
            let falta = [pedido[0] - centro[0], pedido[1] - centro[1]];
            if falta[0].hypot(falta[1]) > 0.3 && volta < 7 {
                chao[0] += falta[0];
                chao[1] += falta[1];
                continue;
            }
            // a mesma postura encostada no piso, para continuar certa se alguém mexer nela depois
            p.quadril = None;
            let natural = corpo::esqueleto(m, &p).quadril.origin[2];
            p.quadril = Some(natural);
            let ajoelhado = joelho.filter(|_| desce > 0.98);
            p.apoio = if desce > 0.5 {
                Apoio::Ajoelhado
            } else if andando {
                Apoio::Andando
            } else if pes.iter().any(|p| !p.plantado) {
                Apoio::UmPe
            } else {
                Apoio::DoisPes
            };
            let ponta = |l: usize| e.pe[l].point([0.75 * m.pe, 0., -m.altura_tornozelo]);
            let mut chao_firme = vec![];
            for (x, erg) in pes.iter().zip([pernas[0].erguido, pernas[1].erguido]).filter(|x| x.0.plantado) {
                let f = Pegada { erguido: erg, ..x.pegada };
                for (de, lado) in [(0., 0.3), (0., -0.3), (-0.25 * f.sola(), 0.5), (-0.25 * f.sola(), -0.5), (-f.sola(), 0.35), (-f.sola(), -0.35)] {
                    let c = mais(f.ponta, no_rumo(f.rumo, [de, lado * m.largura_pe, 0.]));
                    chao_firme.push([c[0], c[1]]);
                }
            }
            if let Some(l) = ajoelhado {
                let j = e.perna[l].origin;
                chao_firme.extend([[30., 0.], [-30., 0.], [0., 30.], [0., -30.]].map(|d| [j[0] + d[0], j[1] + d[1]]));
            }
            *bracos = novos;
            r = Conta {
                altura_livre: livre,
                calcanhar,
                mais_tronco,
                instante: Instante {
                    t,
                    postura: p,
                    lugar: Lugar { pos: [quadril[0], quadril[1], quadril[2] - natural], giro: rumo },
                    etapa: self.marcas.partition_point(|x| x.t <= t + 1e-9).saturating_sub(1),
                    pes,
                    maos,
                    erro_mao: LADOS.map(|l| maos[l].map_or(0., |a| norm(sub(e.pega[l], a)))),
                    erro_pe: LADOS.map(|l| norm(sub(ponta(l), pes[l].pegada.ponta))),
                    mao_ocupada: novos.map(|x| x.is_some()),
                    joelho: ajoelhado,
                    centro,
                    equilibrio: folga_do_apoio([centro[0], centro[1]], chao_firme),
                    andando,
                },
            };
            break;
        }
        r
    }
}

/// O que já se sabe de um instante pelas voltas anteriores.
struct Pedido {
    t: f64,
    altura: Option<f64>,
    calcanhar: Option<[f64; 2]>,
    ajuda: f64,
}

struct Conta {
    instante: Instante,
    /// altura do quadril que as duas pernas alcançam aqui
    altura_livre: f64,
    calcanhar: [f64; 2],
    /// inclinação a mais do tronco para as mãos chegarem
    mais_tronco: f64,
}

impl Conta {
    fn vazia() -> Conta {
        let p = Pisada { pegada: Pegada { ponta: [0.; 3], rumo: 0., erguido: 0., apoiado: 0. }, plantado: false };
        Conta {
            instante: Instante { t: 0., postura: Postura::default(), lugar: Lugar::default(), etapa: 0, pes: [p; 2], maos: [None; 2], mao_ocupada: [false; 2], erro_mao: [0.; 2], erro_pe: [0.; 2], joelho: None, centro: [0.; 3], equilibrio: None, andando: false },
            altura_livre: 0.,
            calcanhar: [0.; 2],
            mais_tronco: 0.,
        }
    }
}

fn pegada_do_lado(m: &Medidas, meia: f64, lado: usize, centro: V3, giro: f64) -> Pegada {
    Pegada::inteira(m, mais(centro, no_rumo(giro, [0., sinal(lado) * meia, 0.])), giro)
}

/// Onde o joelho encosta quando o pé está na ponta, com o calcanhar para cima.
fn joelho_no_chao(m: &Medidas, p: &Pegada) -> V3 {
    let l2 = segmentos_da_perna(m).1;
    let a = p.tornozelo(m, PE_AJOELHADO);
    let r = raio_joelho(m);
    let cai = a[2] - p.ponta[2] - r;
    let q = mais(a, no_rumo(p.rumo, [(l2 * l2 - cai * cai).max(0.).sqrt(), 0., 0.]));
    [q[0], q[1], p.ponta[2] + r]
}

/// Posição ao longo da linha, em mm a partir de `a`, do ponto que fica `frente` adiante de `p` na planta.
fn na_linha(a: V3, b: V3, p: V3, rumo: f64, frente: f64) -> f64 {
    let u = uni(sub(b, a));
    let d = sub(mais(p, no_rumo(rumo, [frente, 0., 0.])), a);
    (d[0] * u[0] + d[1] * u[1]) / (u[0] * u[0] + u[1] * u[1]).max(1e-9)
}

/// O braço ou o antebraço, com a grossura do corpo, entra no corrimão que a mão segura.
fn braco_no_tubo(m: &Medidas, e: &corpo::Esqueleto, l: usize, alvo: &Alvo) -> bool {
    let Alvo::Corrimao { a, b, .. } = alvo else { return false };
    let (u, longe, k) = (uni(sub(*b, *a)), norm(sub(*b, *a)), corpo::largura(m));
    let ate_o_tubo = |p: V3| norm(sub(p, mais(*a, vezes(u, dot(sub(p, *a), u).clamp(0., longe)))));
    [(&e.braco[l], m.braco, 40.), (&e.antebraco[l], m.antebraco - 40., 32.)]
        .into_iter()
        .any(|(lugar, comprido, raio)| (0..=20).any(|n| ate_o_tubo(lugar.point([0., 0., -comprido * n as f64 / 20.])) < RAIO_DO_TUBO + raio * k + 1.))
}

/// Distância do ombro à mão com o cotovelo em [`COTOVELO_NO_TUBO`].
fn perto_do_ombro(m: &Medidas) -> f64 {
    let (l1, l2) = (m.braco, m.antebraco + m.mao / 2.);
    (l1 * l1 + l2 * l2 + 2. * l1 * l2 * COTOVELO_NO_TUBO.to_radians().cos()).sqrt()
}

/// Ponto da pegada para um valor da junta, entre os amostrados.
fn ponto_do_curso(pontos: &[(f64, V3)], v: f64) -> V3 {
    let ultimo = pontos.len() - 1;
    if ultimo == 0 {
        return pontos[0].1;
    }
    let (de, ate) = (pontos[0].0, pontos[ultimo].0);
    let k = if (ate - de).abs() < 1e-12 { 0. } else { ((v - de) / (ate - de)).clamp(0., 1.) } * ultimo as f64;
    let i = (k as usize).min(ultimo - 1);
    let (a, b) = (pontos[i].1, pontos[i + 1].1);
    mais(a, vezes(sub(b, a), k - i as f64))
}

/// Pior valor numa janela de `meia` segundos para cada lado e depois a média na mesma janela.
fn envelope(v: &[f64], meia: f64, pior: fn(f64, f64) -> f64) -> Vec<f64> {
    let k = (meia * TAXA).round() as usize;
    let janela = |i: usize| i.saturating_sub(k)..(i + k + 1).min(v.len());
    let a: Vec<f64> = (0..v.len()).map(|i| v[janela(i)].iter().copied().fold(v[i], pior)).collect();
    (0..v.len()).map(|i| a[janela(i)].iter().sum::<f64>() / janela(i).len() as f64).collect()
}

/// Um número do roteiro que faria a conta explodir.
fn estranho(e: &Etapa) -> bool {
    let ruim = |x: &f64| !x.is_finite() || x.abs() > 1e7;
    let pontos = |p: &[Option<V3>; 2]| p.iter().flatten().flatten().any(ruim);
    match &e.acao {
        Acao::Andar { ate, giro, .. } => ate.iter().chain(giro).any(ruim),
        Acao::Virar { giro } => ruim(giro),
        Acao::Subir(s) | Acao::Descer { escada: s, .. } => s.degraus.iter().flatten().chain(&s.chegada).chain([&s.chao, &s.profundidade]).chain(s.corrimao.iter().flatten().flatten().flatten()).any(ruim),
        Acao::Passar(p) => p.pontos.iter().any(|(v, q)| ruim(v) || q.iter().any(ruim)) || p.caminho.iter().flatten().any(ruim) || ruim(&p.tempo) || p.giro.iter().any(ruim),
        Acao::MoverSozinha { curva, .. } => curva.is_empty() || curva.iter().any(|(t, v)| ruim(t) || *t < 0. || ruim(v)) || curva.windows(2).any(|w| w[1].0 < w[0].0),
        Acao::Maos { pontos: p, tempo, tronco } => pontos(p) || ruim(tempo) || ruim(tronco) || *tempo < 0.,
        Acao::Agachar { tempo, pontos: p } | Acao::Ajoelhar { tempo, pontos: p, .. } => pontos(p) || ruim(tempo) || *tempo < 0.,
        Acao::Inclinar { graus, tempo } => ruim(graus) || ruim(tempo) || *tempo < 0.,
        Acao::Esperar { tempo } => ruim(tempo) || *tempo < 0.,
    }
}

/// Transforma o roteiro em movimento para um corpo que começa em `lugar`.
pub fn simular(m: &Medidas, lugar: &Lugar, etapas: &[Etapa]) -> Result<Movimento, String> {
    if etapas.is_empty() {
        return Err("O roteiro está vazio: ponha pelo menos uma ação.".into());
    }
    if let Some(e) = m.erro() {
        return Err(e.into());
    }
    let mut g = Gerador::novo(m, lugar);
    g.t = 0.4;
    for (i, e) in etapas.iter().enumerate() {
        let onde = |x: String| format!("Ação {} ({}): {x}", i + 1, e.nome);
        if estranho(e) {
            return Err(onde("há um número inválido ou um tempo fora de ordem.".into()));
        }
        g.marcas.push(Marca { t: if i == 0 { 0. } else { g.t }, nome: e.nome.clone() });
        g.fazer(&e.acao).map_err(onde)?;
        if g.t > DURACAO_MAX {
            return Err(onde(format!("a sequência passou de {DURACAO_MAX} segundos; divida o roteiro.")));
        }
    }
    let peca = g.trilhas.iter().filter_map(|x| x.pontos.last()).fold(0., |a: f64, p| a.max(p.0));
    let fim = (g.t + 0.4).max(peca.min(DURACAO_MAX));
    for l in LADOS {
        g.maos[l].iter_mut().filter(|u| u.t1 > fim).for_each(|u| u.t1 = fim + VOLTA);
    }
    let instantes = g.contar_soltando(fim);
    Ok(Movimento { instantes, marcas: g.marcas, trilhas: g.trilhas })
}

impl Movimento {
    pub fn duracao(&self) -> f64 {
        self.instantes.last().map_or(0., |i| i.t)
    }

    /// Animação para guardar na montagem, sem os quadros que a reta entre dois outros já reproduz.
    pub fn animacao(&self) -> Animacao {
        const GRAUS: f64 = 0.03;
        const MM: f64 = 0.3;
        /// quadro nenhum fica mais longe que isto do anterior: a conta de cada trecho não cresce sem fim
        const LONGE: usize = 45;
        let arredonda = |x: f64| (x * 1e4).round() / 1e4;
        let todos: Vec<Quadro> = self
            .instantes
            .iter()
            .map(|i| {
                let mut p = i.postura;
                p.g = p.g.map(arredonda);
                p.giro_perna = p.giro_perna.map(|g| g.map(arredonda));
                p.quadril = p.quadril.map(arredonda);
                Quadro { t: arredonda(i.t), postura: p, lugar: Lugar { pos: i.lugar.pos.map(arredonda), giro: arredonda(i.lugar.giro) } }
            })
            .collect();
        let serve = |a: usize, b: usize| {
            (a + 1..b).all(|j| {
                let k = (todos[j].t - todos[a].t) / (todos[b].t - todos[a].t);
                let (p, l) = (todos[a].postura.entre(&todos[b].postura, k), todos[a].lugar.entre(&todos[b].lugar, k));
                let (q, o) = (&todos[j].postura, &todos[j].lugar);
                let alto = |p: &Postura, l: &Lugar| p.quadril.unwrap_or(0.) + l.pos[2];
                p.apoio == q.apoio
                    && (0..N).all(|i| (p.g[i] - q.g[i]).abs() < GRAUS)
                    && LADOS.iter().all(|&s| (0..2).all(|i| (p.giro_perna[s][i] - q.giro_perna[s][i]).abs() < GRAUS))
                    && (l.giro - o.giro).abs() < GRAUS
                    && (0..2).all(|i| (l.pos[i] - o.pos[i]).abs() < MM)
                    && (alto(&p, &l) - alto(q, o)).abs() < MM
            })
        };
        let mut quadros = vec![];
        let mut a = 0;
        while a < todos.len() {
            quadros.push(todos[a]);
            let mut b = a + 1;
            while b + 1 < todos.len() && b + 1 - a <= LONGE && serve(a, b + 1) {
                b += 1;
            }
            a = b;
        }
        Animacao { quadros, trilhas: self.trilhas.clone(), marcas: self.marcas.clone() }
    }
}

#[cfg(test)]
#[path = "roteiro_tests.rs"]
mod testes;
