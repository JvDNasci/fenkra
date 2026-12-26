// SPDX-License-Identifier: LGPL-2.1-or-later
//! Remoção de material por mapa de alturas, tempo e reprodução do programa lido de volta.
//!
//! O bloco vira uma grade: cada célula guarda a altura do material que resta. A ferramenta anda em
//! segmentos; a célula coberta desce para a menor altura que a ferramenta teve sobre ela. Para fresa reta
//! e segmento reto a conta é exata em cada centro de célula; o erro é só o tamanho da célula na parede.
//!
//! A forma da ponta está toda em `Ponta`: reta, em cone (broca) ou esférica.

use crate::geo::{self, P2, P3};
use crate::interprete::Lido;
use crate::preparo::Caixa;
use fenkra_core::cam::{Ferramenta, Maquina, TipoFerramenta};

#[derive(Clone, Debug, PartialEq)]
pub struct Mapa {
    pub origem: P2,
    pub cel: f64,
    pub nx: usize,
    pub ny: usize,
    pub alt: Vec<f32>,
    pub base: f64,
}

/// Forma da ponta: raio e subida do cone (0 = reta), ou meia esfera de raio `raio`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ponta {
    pub raio: f64,
    pub cone: f64,
    pub esfera: bool,
}

impl Ponta {
    pub fn de(f: &Ferramenta) -> Self {
        let cone = if f.tipo == TipoFerramenta::Broca { 1. / (0.5 * f.angulo_ponta).to_radians().tan() } else { 0. };
        Ponta { raio: 0.5 * f.diametro, cone, esfera: f.tipo == TipoFerramenta::Esferica }
    }
    pub fn reta(raio: f64) -> Self {
        Ponta { raio, cone: 0., esfera: false }
    }
}

/// Quadrilátero da superfície do mapa, com a normal e a classe da célula mais alta.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quadra {
    pub v: [P3; 4],
    pub n: P3,
    pub classe: Classe,
}

/// O que a comparação com a peça diz de uma célula.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Classe {
    #[default]
    Certa,
    /// falta tirar material
    Sobra,
    /// o corte entrou na peça
    Invasao,
    /// bloco em volta da peça
    Fora,
}

impl Mapa {
    pub fn do_bloco(b: &Caixa, cel: f64) -> Self {
        let t = b.tamanho();
        let n = |v: f64| ((v / cel - 1e-9).ceil() as usize).clamp(1, 4000);
        let (nx, ny) = (n(t[0]), n(t[1]));
        Mapa { origem: [b.min[0], b.min[1]], cel, nx, ny, alt: vec![b.max[2] as f32; nx * ny], base: b.min[2] }
    }

    /// Doze células no diâmetro da menor ferramenta, sem passar de `max` células por lado.
    pub fn celula(b: &Caixa, menor_diametro: f64, max: usize) -> f64 {
        let t = b.tamanho();
        let maior = t[0].max(t[1]).max(1.);
        let min = maior / max as f64;
        (menor_diametro / 12.).min(maior / 40.).max(min)
    }

    pub fn centro(&self, i: usize, j: usize) -> P2 {
        [self.origem[0] + (i as f64 + 0.5) * self.cel, self.origem[1] + (j as f64 + 0.5) * self.cel]
    }

    /// Visita as células cobertas por um disco de raio `r` ao longo do segmento, com a menor altura da
    /// ponta sobre cada uma. `f` devolve `false` para parar.
    fn visitar(&self, a: P3, b: P3, p: Ponta, mut f: impl FnMut(usize, f64) -> bool) {
        let r = p.raio;
        let faixa = |k: usize, n: usize| {
            let lo = (a[k].min(b[k]) - r - self.origem[k]) / self.cel - 0.5;
            let hi = (a[k].max(b[k]) + r - self.origem[k]) / self.cel - 0.5;
            (lo.ceil().max(0.) as usize, if hi < 0. { 0 } else { (hi.floor() as usize + 1).min(n) })
        };
        let ((i0, i1), (j0, j1)) = (faixa(0, self.nx), faixa(1, self.ny));
        let (dx, dy, dz) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
        let l2 = dx * dx + dy * dy;
        for j in j0..j1 {
            for i in i0..i1 {
                let c = self.centro(i, j);
                let (ux, uy) = (c[0] - a[0], c[1] - a[1]);
                let z = if l2 < 1e-16 {
                    let d2 = ux * ux + uy * uy;
                    if d2 > r * r {
                        continue;
                    }
                    a[2].min(b[2]) + if p.esfera { r - (r * r - d2).max(0.).sqrt() } else { p.cone * d2.sqrt() }
                } else {
                    let t = (ux * dx + uy * dy) / l2;
                    let d2 = (ux * ux + uy * uy - t * t * l2).max(0.);
                    if d2 > r * r {
                        continue;
                    }
                    let meia = ((r * r - d2) / l2).sqrt();
                    let (t0, t1) = ((t - meia).max(0.), (t + meia).min(1.));
                    if t0 > t1 {
                        continue;
                    }
                    if p.esfera {
                        // ponto mais baixo da esfera sobre a célula: a derivada zera em −m·ρ/√(1 + m²)
                        let l = l2.sqrt();
                        let (rho, m) = ((r * r - d2).max(0.).sqrt(), dz / l);
                        let x = (-m * rho / (1. + m * m).sqrt()).clamp((t0 - t) * l, (t1 - t) * l);
                        a[2] + dz * (t + x / l) + r - (rho * rho - x * x).max(0.).sqrt()
                    } else if p.cone == 0. {
                        a[2] + dz * if dz < 0. { t1 } else { t0 }
                    } else {
                        // a broca só anda na vertical; se andar de lado, vale a amostra mais baixa
                        (0..=8).map(|k| t0 + (t1 - t0) * k as f64 / 8.).map(|s| a[2] + dz * s + p.cone * (d2 + (s - t).powi(2) * l2).sqrt()).fold(f64::MAX, f64::min)
                    }
                };
                if !f(j * self.nx + i, z) {
                    return;
                }
            }
        }
    }

    /// Corta o segmento.
    pub fn cortar(&mut self, a: P3, b: P3, p: Ponta) {
        let base = self.base;
        let mut alt = std::mem::take(&mut self.alt);
        self.visitar(a, b, p, |k, z| {
            let z = z.max(base) as f32;
            if z < alt[k] {
                alt[k] = z;
            }
            true
        });
        self.alt = alt;
    }

    /// Há material mais alto que a ferramenta (`sobe` acima da ponta) sob o segmento? Célula na altura da
    /// base está vazia: a ponta que passou do fundo do bloco não encosta em nada ali.
    pub fn toca(&self, a: P3, b: P3, p: Ponta, sobe: f64) -> bool {
        let mut t = false;
        self.visitar(a, b, p, |k, z| {
            t = f64::from(self.alt[k]) > (z + sobe).max(self.base) + 0.005;
            !t
        });
        t
    }

    /// Maior altura de material que a ponta encontra no segmento (mm).
    pub fn profundidade(&self, a: P3, b: P3, p: Ponta) -> f64 {
        let mut h = 0_f64;
        self.visitar(a, b, p, |k, z| {
            h = h.max(f64::from(self.alt[k]) - z.max(self.base));
            true
        });
        h
    }

    /// Volume que resta acima da base (mm³).
    pub fn volume(&self) -> f64 {
        self.alt.iter().map(|z| f64::from(*z) - self.base).sum::<f64>() * self.cel * self.cel
    }

    /// Altura da peça em cada célula (a base onde não há peça), para comparar com o que sobrou.
    pub fn da_peca(&self, tris: &[[P3; 3]]) -> Mapa {
        let mut m = Mapa { alt: vec![self.base as f32; self.alt.len()], ..self.clone() };
        for t in tris {
            let [a, b, c] = *t;
            let det = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
            if det < 1e-12 {
                continue;
            }
            let lim = |k: usize, n: usize| {
                let lo = a[k].min(b[k]).min(c[k]);
                let hi = a[k].max(b[k]).max(c[k]);
                (((lo - m.origem[k]) / m.cel - 0.5).ceil().max(0.) as usize, (((hi - m.origem[k]) / m.cel + 0.5).max(0.) as usize).min(n))
            };
            let ((i0, i1), (j0, j1)) = (lim(0, m.nx), lim(1, m.ny));
            for j in j0..j1 {
                for i in i0..i1 {
                    let p = m.centro(i, j);
                    let u = ((p[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (p[1] - a[1])) / det;
                    let v = ((b[0] - a[0]) * (p[1] - a[1]) - (p[0] - a[0]) * (b[1] - a[1])) / det;
                    if u >= -1e-9 && v >= -1e-9 && u + v <= 1. + 1e-9 {
                        let z = (a[2] + u * (b[2] - a[2]) + v * (c[2] - a[2])) as f32;
                        let k = j * m.nx + i;
                        m.alt[k] = m.alt[k].max(z);
                    }
                }
            }
        }
        m
    }

    /// Superfície para desenhar: quadriláteros, juntando células iguais em cada fileira. `classes` tem
    /// uma por célula, ou é vazia.
    pub fn superficie(&self, classes: &[Classe]) -> Vec<Quadra> {
        let mut q = vec![];
        let (x, y) = (|i: usize| self.origem[0] + i as f64 * self.cel, |j: usize| self.origem[1] + j as f64 * self.cel);
        // altura em décimos de mícron e classe: igualdade exata nas corridas
        let h = |i: isize, j: isize| -> (i64, Classe) {
            if i < 0 || j < 0 || i >= self.nx as isize || j >= self.ny as isize {
                return ((self.base * 1000.).round() as i64, Classe::Certa);
            }
            let k = j as usize * self.nx + i as usize;
            ((f64::from(self.alt[k]) * 1000.).round() as i64, classes.get(k).copied().unwrap_or_default())
        };
        let mm = |z: i64| z as f64 / 1000.;
        let base = (self.base * 1000.).round() as i64;
        for j in 0..self.ny {
            let mut i = 0;
            while i < self.nx {
                let z = h(i as isize, j as isize);
                let mut k = i + 1;
                while k < self.nx && h(k as isize, j as isize) == z {
                    k += 1;
                }
                if z.0 > base || z.1 == Classe::Invasao {
                    let c = mm(z.0);
                    q.push(Quadra { v: [[x(i), y(j), c], [x(k), y(j), c], [x(k), y(j + 1), c], [x(i), y(j + 1), c]], n: [0., 0., 1.], classe: z.1 });
                }
                i = k;
            }
        }
        // paredes entre vizinhas, também em corridas
        type Par = ((i64, Classe), (i64, Classe));
        let mut parede = |a_b: &dyn Fn(usize) -> Par, n: usize, faz: &dyn Fn(usize, usize, f64, f64, f64) -> ([P3; 4], P3)| {
            let mut i = 0;
            while i < n {
                let (a, b) = a_b(i);
                let mut k = i + 1;
                while k < n && a_b(k) == (a, b) {
                    k += 1;
                }
                if a.0 != b.0 {
                    let (lo, hi, s) = if a.0 > b.0 { (b, a, 1.) } else { (a, b, -1.) };
                    let (v, n) = faz(i, k, mm(lo.0), mm(hi.0), s);
                    q.push(Quadra { v, n, classe: hi.1 });
                }
                i = k;
            }
        };
        for j in 0..=self.ny {
            parede(&|i| (h(i as isize, j as isize - 1), h(i as isize, j as isize)), self.nx, &|i, k, lo, hi, s| ([[x(i), y(j), lo], [x(k), y(j), lo], [x(k), y(j), hi], [x(i), y(j), hi]], [0., s, 0.]));
        }
        for i in 0..=self.nx {
            parede(&|j| (h(i as isize - 1, j as isize), h(i as isize, j as isize)), self.ny, &|j, k, lo, hi, s| ([[x(i), y(j), lo], [x(i), y(k), lo], [x(i), y(k), hi], [x(i), y(j), hi]], [s, 0., 0.]));
        }
        q
    }
}

/// Peça usinada contra a peça modelada, célula a célula.
#[derive(Clone, Debug, PartialEq)]
pub struct Comparacao {
    pub classes: Vec<Classe>,
    /// material que falta tirar: volume (mm³) e maior altura (mm)
    pub sobra: f64,
    pub sobra_max: f64,
    /// material tirado da peça: volume (mm³) e maior profundidade (mm)
    pub invasao: f64,
    pub invasao_max: f64,
}

/// Compara o que restou com a peça. `silhueta` é o contorno externo da peça, sem os furos: fora dele o
/// bloco não conta como sobra. Célula na beira de uma parede só conta se as oito vizinhas concordam,
/// porque ali a grade não sabe de que lado está; a invasão mais fina que isso quem pega é a conta por
/// áreas (`verifica`).
pub fn comparar(resto: &Mapa, tris: &[[P3; 3]], silhueta: &[geo::Laco], tol: f64) -> Comparacao {
    let peca = resto.da_peca(tris);
    let (nx, ny) = (resto.nx as isize, resto.ny as isize);
    let mut dentro = vec![false; resto.alt.len()];
    // varredura por linha: os cruzamentos com o contorno ligam e desligam
    for j in 0..resto.ny {
        let y = resto.centro(0, j)[1];
        let mut xs: Vec<f64> = vec![];
        for l in silhueta {
            for i in 0..l.len() {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                if (a[1] > y) != (b[1] > y) {
                    xs.push(a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]));
                }
            }
        }
        xs.sort_by(f64::total_cmp);
        for par in xs.chunks_exact(2) {
            for i in 0..resto.nx {
                let x = resto.centro(i, j)[0];
                dentro[j * resto.nx + i] |= x > par[0] && x < par[1];
            }
        }
    }
    let mut c = Comparacao { classes: vec![Classe::Certa; resto.alt.len()], sobra: 0., sobra_max: 0., invasao: 0., invasao_max: 0. };
    let area = resto.cel * resto.cel;
    for j in 0..ny {
        for i in 0..nx {
            let k = (j * nx + i) as usize;
            if !dentro[k] {
                c.classes[k] = Classe::Fora;
                continue;
            }
            let r = f64::from(resto.alt[k]);
            let (mut lo, mut hi) = (f64::MAX, f64::MIN);
            for (di, dj) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b))) {
                let (x, y) = (i + di, j + dj);
                let z = if x < 0 || y < 0 || x >= nx || y >= ny { peca.base } else { f64::from(peca.alt[(y * nx + x) as usize]) };
                (lo, hi) = (lo.min(z), hi.max(z));
            }
            if r > hi + tol {
                c.classes[k] = Classe::Sobra;
                c.sobra += (r - hi) * area;
                c.sobra_max = c.sobra_max.max(r - hi);
            } else if r < lo - tol {
                c.classes[k] = Classe::Invasao;
                c.invasao += (lo - r) * area;
                c.invasao_max = c.invasao_max.max(lo - r);
            }
        }
    }
    c
}

/// Movimento lido em segmentos retos (o arco vira cordas), com a ponta de partida.
pub fn segmentos(m: &Lido) -> Vec<(P3, P3)> {
    let Some(arco) = m.arco else { return vec![(m.de, m.a)] };
    if m.de.iter().chain(&m.a).chain(&arco.centro).any(|v| !v.is_finite()) {
        return vec![(m.de, m.a)];
    }
    let pts = geo::pontos_do_arco([m.de[0], m.de[1]], [m.a[0], m.a[1]], arco.centro, arco.horario, 0.002);
    let n = pts.len() as f64;
    let mut a = m.de;
    pts.iter().enumerate().map(|(k, p)| {
        let b = [p[0], p[1], m.de[2] + (m.a[2] - m.de[2]) * (k + 1) as f64 / n];
        (std::mem::replace(&mut a, b), b)
    }).collect()
}

/// Um pedaço do caminho na linha do tempo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Passo {
    pub a: P3,
    pub b: P3,
    pub rapido: bool,
    pub op: Option<u32>,
    pub linha: u32,
    /// instante em que termina (s)
    pub fim: f64,
    pub ponta: Ponta,
    /// o feixe atravessa o bloco inteiro
    pub atravessa: bool,
}

/// Duração de um segmento: avanço programado no corte, velocidade máxima no rápido; sem aceleração.
fn duracao(a: P3, b: P3, m: &Lido, maq: &Maquina) -> f64 {
    let (xy, z) = ((b[0] - a[0]).hypot(b[1] - a[1]), (b[2] - a[2]).abs());
    let min = if m.rapido { (xy / maq.rapido[0].max(1.)).max(z / maq.rapido[1].max(1.)) } else { xy.hypot(z) / m.f.min(maq.avanco_max[0].max(1.)).max(1.) };
    if min.is_finite() { min * 60. } else { 0. }
}

/// Linha do tempo com cópias do mapa de tempos em tempos, para ir a qualquer instante sem refazer tudo.
#[derive(Clone, Debug)]
pub struct Simulacao {
    pub passos: Vec<Passo>,
    marcos: Vec<(usize, Mapa)>,
}

impl Simulacao {
    pub fn nova(passos: Vec<Passo>, bloco: &Caixa, cel: f64) -> Self {
        let mut m = Mapa::do_bloco(bloco, cel);
        let cada = passos.len() / 40 + 1;
        let mut marcos = vec![(0, m.clone())];
        for (i, p) in passos.iter().enumerate() {
            aplicar(&mut m, p, 0., 1.);
            if (i + 1) % cada == 0 {
                marcos.push((i + 1, m.clone()));
            }
        }
        Simulacao { passos, marcos }
    }
    pub fn duracao(&self) -> f64 {
        self.passos.last().map_or(0., |p| p.fim)
    }
    /// Passo em andamento no instante `t` e a fração dele já feita.
    pub fn em(&self, t: f64) -> (usize, f64) {
        let i = self.passos.partition_point(|p| p.fim < t);
        if i >= self.passos.len() {
            return (self.passos.len(), 0.);
        }
        let ini = if i == 0 { 0. } else { self.passos[i - 1].fim };
        let d = self.passos[i].fim - ini;
        (i, if d > 0. { ((t - ini) / d).clamp(0., 1.) } else { 1. })
    }
    /// Onde a ferramenta está.
    pub fn posicao(&self, t: f64) -> Option<P3> {
        let (i, k) = self.em(t);
        match self.passos.get(i) {
            Some(p) => Some([0, 1, 2].map(|e| p.a[e] + (p.b[e] - p.a[e]) * k)),
            None => self.passos.last().map(|p| p.b),
        }
    }
    /// Instante em que a linha do G-code começa a ser executada.
    pub fn instante(&self, linha: u32) -> Option<f64> {
        let i = self.passos.iter().position(|p| p.linha == linha)?;
        Some(if i == 0 { 0. } else { self.passos[i - 1].fim })
    }
    pub fn mapa(&self, t: f64) -> Mapa {
        let (i, k) = self.em(t);
        let (n, m) = &self.marcos[self.marcos.partition_point(|(n, _)| *n <= i) - 1];
        let mut m = m.clone();
        self.percorrer(&mut m, (*n, 0.), (i, k));
        m
    }
    /// Leva um mapa do instante `de` até `ate` (os dois como em [`Simulacao::em`]): é o que a reprodução
    /// usa a cada quadro, sem voltar ao marco.
    pub fn percorrer(&self, m: &mut Mapa, de: (usize, f64), ate: (usize, f64)) {
        for i in de.0..=ate.0 {
            let Some(p) = self.passos.get(i) else { break };
            let k0 = if i == de.0 { de.1 } else { 0. };
            let k1 = if i == ate.0 { ate.1 } else { 1. };
            if k1 > k0 {
                aplicar(m, p, k0, k1);
            }
        }
    }
}

/// Corta o passo da fração `k0` até `k1`.
pub fn aplicar(m: &mut Mapa, p: &Passo, k0: f64, k1: f64) {
    if p.rapido {
        return;
    }
    let em = |k: f64| [0, 1, 2].map(|e| p.a[e] + (p.b[e] - p.a[e]) * k);
    let (mut a, mut b) = (em(k0), em(k1));
    let mut ponta = p.ponta;
    if p.atravessa {
        (a[2], b[2]) = (m.base, m.base);
        ponta.raio = ponta.raio.max(0.75 * m.cel);
    }
    m.cortar(a, b, ponta);
}

/// Põe os movimentos lidos na linha do tempo. `quem` diz a operação e a ferramenta de cada linha.
pub fn linha_do_tempo<'a>(movs: &[Lido], maq: &Maquina, quem: impl Fn(u32) -> Option<(Option<u32>, &'a Ferramenta)>) -> Vec<Passo> {
    let mut t = 0.;
    let mut out = vec![];
    for m in movs {
        let Some((op, f)) = quem(m.linha) else { continue };
        if m.de.iter().chain(&m.a).any(|v| v.is_nan()) {
            continue;
        }
        for (a, b) in segmentos(m) {
            t += duracao(a, b, m, maq);
            out.push(Passo { a, b, rapido: m.rapido || !m.ligado, op, linha: m.linha, fim: t, ponta: Ponta::de(f), atravessa: f.tipo == TipoFerramenta::Feixe });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bloco() -> Caixa {
        Caixa { min: [0., 0., -10.], max: [40., 20., 0.] }
    }
    const P: Ponta = Ponta { raio: 3., cone: 0., esfera: false };

    #[test]
    fn rasgo_reto_tira_o_volume_da_conta() {
        // fresa 6 de (10,10) a (30,10) a 2 mm: (20·6 + π·3²)·2 = 296,55 mm³
        let mut m = Mapa::do_bloco(&bloco(), 0.1);
        let v0 = m.volume();
        assert!((v0 - 8000.).abs() < 1.);
        m.cortar([10., 10., -2.], [30., 10., -2.], P);
        assert!((v0 - m.volume() - (120. + 9. * std::f64::consts::PI) * 2.).abs() < 1.5);
    }

    #[test]
    fn rampa_deixa_o_ponto_mais_baixo() {
        let mut m = Mapa::do_bloco(&bloco(), 0.5);
        m.cortar([10., 10., 0.], [30., 10., -2.], P);
        // no centro (20,25; 10,25) a fresa ainda cobre até √(9−0,0625) = 2,99 mm adiante: z = −2·13,24/20
        let k = 20 * 80 + 40;
        assert!((f64::from(m.alt[k]) + 1.324).abs() < 0.01, "{}", m.alt[k]);
    }

    #[test]
    fn toca_so_quando_ha_material() {
        let mut m = Mapa::do_bloco(&bloco(), 0.25);
        assert!(m.toca([10., 10., 5.], [10., 10., -1.], P, 0.));
        assert!(!m.toca([10., 10., 5.], [10., 10., 1.], P, 0.));
        m.cortar([10., 10., 0.], [10., 10., -2.], P);
        assert!(!m.toca([10., 10., 5.], [10., 10., -1.5], P, 0.));
    }

    #[test]
    fn furo_que_passa_da_base_deixa_sair_e_ainda_acusa_a_parede() {
        // bloco de −10 a 0; a fresa fura até −12 e sai
        let mut m = Mapa::do_bloco(&bloco(), 0.25);
        m.cortar([10., 10., 0.], [10., 10., -12.], P);
        assert!(!m.toca([10., 10., -12.], [10., 10., 5.], P, 0.));
        // 1 mm para o lado ainda há parede, também com a ponta abaixo da base
        assert!(m.toca([11., 10., -12.], [11., 10., 5.], P, 0.));
        // e um furo que não chegou à base continua sendo material
        m.cortar([30., 10., 0.], [30., 10., -9.], P);
        assert!(m.toca([30., 10., -12.], [30., 10., 5.], P, 0.));
    }

    #[test]
    fn superficie_do_bloco_inteiro_e_uma_caixa() {
        let q = Mapa::do_bloco(&bloco(), 1.).superficie(&[]);
        let e = |a: P3, b: P3| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
        let area: f64 = q.iter().map(|q| e(q.v[0], q.v[1]) * e(q.v[1], q.v[2])).sum();
        // topo 800 + laterais 2·(40+20)·10 = 1200
        assert!((area - 2000.).abs() < 1e-6, "{area}");
    }

    #[test]
    fn andar_aos_poucos_da_o_mesmo_que_pular() {
        let passo = |a: P3, b: P3, fim| Passo { a, b, rapido: false, op: Some(1), linha: 1, fim, ponta: P, atravessa: false };
        let s = Simulacao::nova(vec![passo([5., 5., -1.], [35., 5., -1.], 10.), passo([35., 5., -1.], [35., 15., -3.], 15.)], &bloco(), 0.5);
        let mut m = s.mapa(0.);
        let mut antes = s.em(0.);
        for k in 1..=30 {
            let ate = s.em(k as f64 * 0.5);
            s.percorrer(&mut m, antes, ate);
            antes = ate;
        }
        let dif = m.alt.iter().zip(&s.mapa(15.).alt).map(|(a, b)| (a - b).abs()).fold(0., f32::max);
        assert!(dif < 1e-4, "{dif}");
        assert_eq!(s.posicao(5.), Some([20., 5., -1.]));
    }

    #[test]
    fn comparacao_separa_sobra_invasao_e_bloco() {
        // peça: placa de 20 × 20 com o topo em −2, no meio do bloco de 40 × 20
        let (a, b, z) = (10., 30., -2.);
        let tris = [[[a, 0., z], [b, 0., z], [b, 20., z]], [[a, 0., z], [b, 20., z], [a, 20., z]]];
        let sil = vec![vec![[a, 0.], [b, 0.], [b, 20.], [a, 20.]]];
        let mut m = Mapa::do_bloco(&bloco(), 0.5);
        let c = comparar(&m, &tris, &sil, 0.02);
        // tudo por tirar: 2 mm sobre a peça (sem a célula da beira que faz divisa com fora)
        assert!((c.sobra_max - 2.).abs() < 1e-6 && c.invasao == 0.);
        m.alt.iter_mut().for_each(|z| *z = -2.5);
        let c = comparar(&m, &tris, &sil, 0.02);
        assert!((c.invasao_max - 0.5).abs() < 1e-6 && c.sobra == 0.);
        // 20 × 20 × 0,5 = 200, menos a célula de 0,5 em toda a beira: 19 × 19 × 0,5 = 180,5
        assert!((c.invasao - 180.5).abs() < 1e-6, "{}", c.invasao);
        assert_eq!(c.classes.iter().filter(|c| **c == Classe::Fora).count(), 40 * 40);
    }
}
