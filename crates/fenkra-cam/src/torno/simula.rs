// SPDX-License-Identifier: LGPL-2.1-or-later
//! Remoção de material no torno: a barra é uma fila de raios ao longo do eixo.
//!
//! Cada célula guarda o raio que resta. A forma da ferramenta é uma curva convexa em volta da ponta
//! programada; o menor raio que ela atinge sobre a célula, num movimento reto, sai de uma busca sobre uma
//! função convexa, sem fatiar o movimento. A rosca aparece como sulcos no lugar em que o V passa a cada
//! volta: por volta do eixo, o volume é o mesmo da hélice.

use super::caminho::Filete;
use crate::geo::P2;
use fenkra_core::torno::{FerramentaTorno, TipoInserto};

/// Parte que corta, em volta da ponta programada.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Forma {
    /// raio da ponta e inclinação da aresta de trás (tangente)
    Externa { rn: f64, t: f64 },
    /// lâmina de `largura`, com a ponta programada na quina da castanha
    Canal { largura: f64 },
    /// V de 60° com meia largura
    Rosca { meia: f64 },
}

impl Forma {
    pub fn de(f: &FerramentaTorno) -> Self {
        match f.tipo {
            TipoInserto::Externa => Forma::Externa { rn: f.raio_ponta, t: f.angulo_descida.clamp(1., 89.).to_radians().tan() },
            TipoInserto::Canal => Forma::Canal { largura: f.largura },
            TipoInserto::Rosca => Forma::Rosca { meia: 0.5 * f.largura },
        }
    }
    /// Quanto a ferramenta ocupa ao longo do eixo até a altura `h` acima da ponta: antes e depois dela.
    pub fn alcance(&self, h: f64) -> [f64; 2] {
        match *self {
            Forma::Externa { rn, t } => [0., rn + rn * (1. + t * t).sqrt() + h.max(0.) / t],
            Forma::Canal { largura } => [0., largura],
            Forma::Rosca { meia } => [-meia, meia],
        }
    }
    /// Altura da aresta acima da ponta, a `s` dela no eixo (positivo = para a ponta livre).
    pub fn altura(&self, s: f64) -> f64 {
        match *self {
            Forma::Externa { rn, t } => {
                let seno = t / (1. + t * t).sqrt();
                let u = s - rn;
                if u <= rn * seno {
                    rn - (rn * rn - u * u).max(0.).sqrt()
                } else {
                    // reta tangente à ponta redonda
                    rn - rn * (1. - seno * seno).sqrt() + (u - rn * seno) * t
                }
            }
            Forma::Canal { .. } => 0.,
            Forma::Rosca { .. } => s.abs() * 3_f64.sqrt(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Barra {
    /// z do começo da primeira célula, do lado da castanha
    pub z0: f64,
    pub dz: f64,
    pub r: Vec<f64>,
}

impl Barra {
    pub fn nova(tras: f64, frente: f64, raio: f64) -> Self {
        let l = (frente - tras).max(1e-3);
        let n = ((l / 0.02).ceil() as usize).clamp(200, 8000);
        Barra { z0: tras, dz: l / n as f64, r: vec![raio; n] }
    }
    pub fn centro(&self, i: usize) -> f64 {
        self.z0 + (i as f64 + 0.5) * self.dz
    }
    /// Volume que resta (mm³).
    pub fn volume(&self) -> f64 {
        std::f64::consts::PI * self.dz * self.r.iter().map(|r| r * r).sum::<f64>()
    }
    /// Menor raio que a ferramenta atinge em cada célula por onde passa, indo de `a` até `b`.
    pub fn visitar(&self, a: P2, b: P2, f: Forma, mut faz: impl FnMut(usize, f64)) {
        if a.iter().chain(&b).any(|v| !v.is_finite()) {
            return;
        }
        let maior = self.r.iter().copied().fold(0., f64::max);
        let r_min = a[1].min(b[1]);
        if r_min >= maior {
            return;
        }
        let [s0, s1] = f.alcance(maior - r_min);
        let (lo, hi) = (a[0].min(b[0]) + s0, a[0].max(b[0]) + s1);
        let i0 = ((lo - self.z0) / self.dz - 0.5).ceil().max(0.) as usize;
        let i1 = (((hi - self.z0) / self.dz - 0.5).floor() + 1.).max(0.) as usize;
        let (dz, dr) = (b[0] - a[0], b[1] - a[1]);
        for i in i0..i1.min(self.r.len()) {
            let s = self.centro(i) - a[0];
            // trecho do movimento em que a ferramenta cobre a célula
            let (mut t0, mut t1) = (0., 1.);
            if dz.abs() < 1e-12 {
                if s < s0 || s > s1 {
                    continue;
                }
            } else {
                let (x, y) = ((s - s0) / dz, (s - s1) / dz);
                t0 = f64::max(t0, x.min(y));
                t1 = f64::min(t1, x.max(y));
                if t0 > t1 {
                    continue;
                }
            }
            let em = |t: f64| a[1] + dr * t + f.altura(s - dz * t);
            // convexa em t: o mínimo está entre os dois terços menores
            for _ in 0..if dz.abs() < 1e-12 { 0 } else { 40 } {
                let (p, q) = (t0 + (t1 - t0) / 3., t1 - (t1 - t0) / 3.);
                if em(p) <= em(q) { t1 = q } else { t0 = p }
            }
            let r = em(t0).min(em(t1)).min(em(0.5 * (t0 + t1))).max(0.);
            faz(i, r);
        }
    }
    /// Corta o movimento; na rosca, um sulco por passo a partir do começo.
    pub fn cortar(&mut self, a: P2, b: P2, passo: Option<f64>, f: Forma, mut viu: impl FnMut(usize, f64)) {
        for (p, q) in sulcos(a, b, passo) {
            let mut novos = vec![];
            self.visitar(p, q, f, |i, r| {
                if r < self.r[i] {
                    novos.push((i, r));
                }
            });
            for (i, r) in novos {
                self.r[i] = r;
                viu(i, r);
            }
        }
    }
    /// Maior profundidade de material no caminho, sem cortar.
    pub fn toca(&self, a: P2, b: P2, f: Forma) -> f64 {
        let mut h = 0.0_f64;
        self.visitar(a, b, f, |i, r| h = h.max(self.r[i] - r));
        h
    }
}

/// Movimento comum como ele é; preso ao fuso, as posições do V a cada volta.
fn sulcos(a: P2, b: P2, passo: Option<f64>) -> Vec<(P2, P2)> {
    let Some(p) = passo.filter(|p| *p > 1e-3) else { return vec![(a, b)] };
    let l = (b[0] - a[0]).abs();
    let n = (l / p + 1e-9).floor() as usize;
    (0..=n.min(100_000)).map(|k| {
        let t = if l > 0. { k as f64 * p / l } else { 0. };
        let q = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        (q, q)
    }).collect()
}

/// Um movimento na linha do tempo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PassoT {
    pub a: P2,
    pub b: P2,
    pub rapido: bool,
    pub passo: Option<f64>,
    pub op: Option<u32>,
    pub linha: u32,
    /// instante em que termina (s)
    pub fim: f64,
    pub forma: Forma,
}

/// Linha do tempo com cópias da barra de tempos em tempos.
#[derive(Clone, Debug)]
pub struct SimulacaoT {
    pub passos: Vec<PassoT>,
    marcos: Vec<(usize, Barra)>,
}

impl SimulacaoT {
    pub fn nova(passos: Vec<PassoT>, barra: Barra) -> Self {
        let cada = passos.len() / 40 + 1;
        let mut b = barra;
        let mut marcos = vec![(0, b.clone())];
        for (i, p) in passos.iter().enumerate() {
            aplicar(&mut b, p, 1.);
            if (i + 1) % cada == 0 {
                marcos.push((i + 1, b.clone()));
            }
        }
        SimulacaoT { passos, marcos }
    }
    pub fn duracao(&self) -> f64 {
        self.passos.last().map_or(0., |p| p.fim)
    }
    /// Movimento em andamento no instante `t` e a fração já feita.
    pub fn em(&self, t: f64) -> (usize, f64) {
        let i = self.passos.partition_point(|p| p.fim < t);
        let Some(p) = self.passos.get(i) else { return (self.passos.len(), 0.) };
        let ini = if i == 0 { 0. } else { self.passos[i - 1].fim };
        let d = p.fim - ini;
        (i, if d > 0. { ((t - ini) / d).clamp(0., 1.) } else { 1. })
    }
    pub fn posicao(&self, t: f64) -> Option<P2> {
        let (i, k) = self.em(t);
        match self.passos.get(i) {
            Some(p) => Some([p.a[0] + (p.b[0] - p.a[0]) * k, p.a[1] + (p.b[1] - p.a[1]) * k]),
            None => self.passos.last().map(|p| p.b),
        }
    }
    /// Instante em que a linha do programa começa.
    pub fn instante(&self, linha: u32) -> Option<f64> {
        let i = self.passos.iter().position(|p| p.linha == linha)?;
        Some(if i == 0 { 0. } else { self.passos[i - 1].fim })
    }
    /// A barra no instante `t`.
    pub fn barra(&self, t: f64) -> Barra {
        let (i, k) = self.em(t);
        let (n, b) = &self.marcos[self.marcos.partition_point(|(n, _)| *n <= i) - 1];
        let mut b = b.clone();
        for p in &self.passos[*n..i] {
            aplicar(&mut b, p, 1.);
        }
        if let Some(p) = self.passos.get(i) {
            aplicar(&mut b, p, k);
        }
        b
    }
}

fn aplicar(b: &mut Barra, p: &PassoT, k: f64) {
    if !p.rapido && k > 0. {
        let ate = [p.a[0] + (p.b[0] - p.a[0]) * k, p.a[1] + (p.b[1] - p.a[1]) * k];
        b.cortar(p.a, ate, p.passo, p.forma, |_, _| {});
    }
}

/// O que sobrou contra a peça.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ComparacaoT {
    /// volume que falta tirar (mm³) e a maior altura (mm)
    pub sobra: f64,
    pub sobra_max: f64,
    /// volume tirado da peça (mm³) e a maior profundidade (mm)
    pub invasao: f64,
    pub invasao_max: f64,
}

/// Raios da peça em cada célula, com as vizinhas: menor e maior. A célula num degrau não sabe de que lado
/// está, então só conta o que passa dos dois.
pub fn alvo(b: &Barra, externo: &[P2], filetes: &[Filete]) -> Vec<[f64; 2]> {
    (0..b.r.len()).map(|i| {
        let z = b.centro(i);
        let (a, c) = (z - b.dz, z + b.dz);
        let mut lo = super::perfil::menor_raio(externo, a, c);
        let hi = super::perfil::maior_raio(externo, a, c);
        if lo == f64::MAX || c > 0. {
            lo = 0.;
        }
        for f in filetes {
            // o filete só cava a própria face: um ressalto ao lado continua protegido
            if z > f.z[0] - f.altura && z < f.z[1] + f.altura && hi <= f.raio + 0.01 {
                lo = lo.min(f.raio - f.altura);
            }
        }
        [lo, hi]
    }).collect()
}

/// Compara entre `limite` e a ponta livre.
pub fn comparar(b: &Barra, alvo: &[[f64; 2]], limite: f64, tol: f64) -> ComparacaoT {
    let mut c = ComparacaoT::default();
    for (i, (r, [lo, hi])) in b.r.iter().zip(alvo).enumerate() {
        if b.centro(i) < limite {
            continue;
        }
        if *r > hi + tol {
            c.sobra += std::f64::consts::PI * (r * r - hi * hi) * b.dz;
            c.sobra_max = c.sobra_max.max(r - hi);
        } else if *r < lo - tol {
            c.invasao += std::f64::consts::PI * (lo * lo - r * r) * b.dz;
            c.invasao_max = c.invasao_max.max(lo - r);
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn passe_reto_tira_o_anel_da_conta() {
        // barra Ø40 × 100; lâmina de 3 encostada em raio 15 de z = 0 a −50: anel π(20² − 15²)·50
        let mut b = Barra::nova(-100., 0., 20.);
        assert!((b.volume() - PI * 400. * 100.).abs() < 1e-6);
        b.cortar([0., 15.], [-50., 15.], None, Forma::Canal { largura: 3. }, |_, _| {});
        assert!((PI * 400. * 100. - b.volume() - PI * (400. - 225.) * 50.).abs() < 1e-6);
    }

    #[test]
    fn mergulho_do_canal_tem_a_largura_da_lamina() {
        let mut b = Barra::nova(-100., 0., 20.);
        b.cortar([-30., 21.], [-30., 12.], None, Forma::Canal { largura: 4. }, |_, _| {});
        assert!((PI * 40000. - b.volume() - PI * (400. - 144.) * 4.).abs() < 1e-6);
    }

    #[test]
    fn ponta_redonda_deixa_o_raio_no_canto() {
        // ponta 1 encosta em r = 10 até z = −20: a célula logo antes da parede fica até 1 mm acima
        let mut b = Barra::nova(-40., 0., 15.);
        let f = Forma::Externa { rn: 1., t: 5_f64.to_radians().tan() };
        b.cortar([2., 10.], [-20., 10.], None, f, |_, _| {});
        let em = |z: f64| b.r[((z - b.z0) / b.dz) as usize];
        assert!((em(-10.) - 10.).abs() < 1e-9);
        assert!((em(-18.99) - 10.).abs() < 1e-3);
        // a meio raio da parede: 1 − √(1 − 0,25) = 0,134
        assert!((em(-19.5) - 10.134).abs() < 0.02, "{}", em(-19.5));
        assert_eq!(em(-20.1), 15.);
    }

    #[test]
    fn rosca_tira_o_volume_dos_sulcos() {
        // passo 2, h = 1,22687, 11 sulcos em 20 mm: cada um tira 2π/√3·(R·h² − h³/3)
        let (r, h) = (10., super::super::caminho::FILETE * 2.);
        let mut b = Barra::nova(-40., 10., r);
        b.cortar([0., r - h], [-20., r - h], Some(2.), Forma::Rosca { meia: 1.5 }, |_, _| {});
        let quer = 11. * 2. * PI / 3_f64.sqrt() * (r * h * h - h * h * h / 3.);
        let tirou = PI * r * r * 50. - b.volume();
        assert!((tirou / quer - 1.).abs() < 0.005, "{tirou} × {quer}");
    }

    #[test]
    fn rapido_dentro_da_barra_encosta() {
        let b = Barra::nova(-50., 0., 10.);
        let f = Forma::Canal { largura: 3. };
        assert_eq!(b.toca([5., 11.], [-20., 11.], f), 0.);
        assert!((b.toca([5., 8.], [-20., 8.], f) - 2.).abs() < 1e-9);
    }
}
