// SPDX-License-Identifier: LGPL-2.1-or-later
//! Posturas no tempo (B209): quadros-chave, caminhada e o conforto ao longo da sequência.

use super::corpo::{self, Apoio, Postura, Seg, BRACO, DIR, ESQ, N_SEG, PERNA};
use super::{metodos, Cor, Lugar, Manequim};
use crate::kin::Grau;
use fenkra_core::Id;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Quadro {
    /// segundos
    pub t: f64,
    pub postura: Postura,
    pub lugar: Lugar,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Animacao {
    /// em ordem de tempo
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub quadros: Vec<Quadro>,
    /// juntas da montagem que se movem junto com a pessoa: a porta que ela abre
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trilhas: Vec<Trilha>,
    /// onde cada ação do roteiro começa
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marcas: Vec<Marca>,
}

/// Valor de uma junta ao longo do tempo, em graus ou mm a partir da posição em que ela foi criada.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Trilha {
    pub junta: Id,
    pub grau: Grau,
    /// tempo e valor, em ordem; entre dois pontos, em linha reta
    pub pontos: Vec<(f64, f64)>,
}

impl Trilha {
    /// Valor no instante; antes do primeiro ponto e depois do último, eles mesmos.
    pub fn valor(&self, t: f64) -> Option<f64> {
        let i = self.pontos.partition_point(|p| p.0 <= t);
        let Some(b) = self.pontos.get(i) else { return self.pontos.last().map(|p| p.1) };
        let Some(a) = i.checked_sub(1).map(|i| self.pontos[i]) else { return Some(b.1) };
        Some(a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0).max(1e-12))
    }

    /// Acrescenta pontos; o que já havia dali para a frente sai.
    pub(super) fn juntar(&mut self, novos: impl IntoIterator<Item = (f64, f64)>) {
        let mut novos = novos.into_iter().peekable();
        if let Some((t, _)) = novos.peek().copied() {
            self.pontos.retain(|p| p.0 < t - 1e-9);
        }
        self.pontos.extend(novos);
    }
}

/// Começo de uma ação, com o nome que a pessoa deu.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Marca {
    pub t: f64,
    pub nome: String,
}

/// Dois quadros mais perto que isto são o mesmo.
const JUNTO: f64 = 0.05;

impl Animacao {
    pub fn duracao(&self) -> f64 {
        self.quadros.last().map_or(0., |q| q.t)
    }

    /// Guarda a postura no tempo; já havendo quadro ali, troca.
    pub fn guardar(&mut self, t: f64, postura: Postura, lugar: Lugar) {
        let t = t.max(0.);
        self.quadros.retain(|q| (q.t - t).abs() > JUNTO);
        self.quadros.push(Quadro { t, postura, lugar });
        self.ordenar();
    }

    /// Nome da ação que está acontecendo no instante.
    pub fn marca_em(&self, t: f64) -> Option<&Marca> {
        self.marcas[..self.marcas.partition_point(|m| m.t <= t + 1e-9)].last()
    }

    pub fn ordenar(&mut self) {
        self.quadros.sort_by(|a, b| a.t.total_cmp(&b.t));
    }

    /// Postura e lugar no instante; antes do primeiro e depois do último, eles mesmos.
    pub fn em(&self, t: f64) -> Option<(Postura, Lugar)> {
        let i = self.quadros.partition_point(|q| q.t <= t);
        let Some(b) = self.quadros.get(i) else { return self.quadros.last().map(|q| (q.postura, q.lugar)) };
        let Some(a) = i.checked_sub(1).map(|i| &self.quadros[i]) else { return Some((b.postura, b.lugar)) };
        let k = ((t - a.t) / (b.t - a.t).max(1e-9)).clamp(0., 1.);
        Some((a.postura.entre(&b.postura, k), a.lugar.entre(&b.lugar, k)))
    }
}

/// Um instante avaliado. Nos métodos com lado, vale o pior dos dois.
#[derive(Clone, PartialEq, Debug)]
pub struct Amostra {
    pub t: f64,
    pub indice: f64,
    pub partes: [Cor; N_SEG],
    pub rula: u8,
    pub reba: u8,
}

pub fn avaliar(m: &Manequim, p: &Postura, t: f64) -> Amostra {
    let e = corpo::esqueleto(&m.medidas, p);
    let c = m.conforto_de(p);
    let pior = |f: &dyn Fn(usize) -> u8| f(ESQ).max(f(DIR));
    Amostra { t, indice: c.indice, partes: c.partes, rula: pior(&|l| metodos::rula(p, &e, &m.tarefa, l).total), reba: pior(&|l| metodos::reba(p, &m.tarefa, l).total) }
}

/// A sequência inteira em `n` partes iguais (n + 1 instantes). Sem dois quadros não há sequência.
pub fn serie(m: &Manequim, n: usize) -> Vec<Amostra> {
    let a = &m.animacao;
    let (Some(ini), fim) = (a.quadros.first().map(|q| q.t), a.duracao()) else { return vec![] };
    if fim - ini < 1e-6 || n == 0 {
        return vec![];
    }
    (0..=n)
        .filter_map(|i| {
            let t = ini + (fim - ini) * i as f64 / n as f64;
            a.em(t).map(|(p, _)| avaliar(m, &p, t))
        })
        .collect()
}

/// Segundos que cada parte passa no vermelho (regra dos trapézios sobre a série).
pub fn tempo_no_vermelho(s: &[Amostra]) -> [f64; N_SEG] {
    let mut v = [0.; N_SEG];
    for w in s.windows(2) {
        let dt = w[1].t - w[0].t;
        for g in Seg::TODOS {
            let i = g as usize;
            let k = (w[0].partes[i] == Cor::Vermelha) as u8 + (w[1].partes[i] == Cor::Vermelha) as u8;
            v[i] += dt * k as f64 / 2.;
        }
    }
    v
}

/// Acrescenta uma caminhada em linha reta até o ponto do piso, em passos iguais. O balanço das pernas e
/// dos braços é figura, não medida de marcha. Devolve quantos passos deu.
pub fn caminhar(m: &mut Manequim, destino: [f64; 2], velocidade: f64, passo: f64) -> Result<usize, &'static str> {
    if !(velocidade > 0. && passo > 0.) {
        return Err("Velocidade e passo precisam ser maiores que zero.");
    }
    if m.animacao.quadros.is_empty() {
        m.animacao.guardar(0., m.postura, m.lugar);
    }
    let Some(ultimo) = m.animacao.quadros.last().copied() else { return Err("Guarde um quadro antes de caminhar.") };
    let de = ultimo.lugar.pos;
    let (dx, dy) = (destino[0] - de[0], destino[1] - de[1]);
    let longe = dx.hypot(dy);
    if longe < 10. {
        return Err("O destino é o lugar onde o manequim já está.");
    }
    let n = (longe / passo).ceil().max(1.) as usize;
    if n > 500 {
        return Err("Caminhada longa demais: use um passo maior ou um destino mais perto.");
    }
    let giro = dy.atan2(dx).to_degrees();
    // vira no lugar antes de sair
    let volta = ((giro - ultimo.lugar.giro + 180.).rem_euclid(360.) - 180.).abs();
    let em_pe = Postura::prontas()[0].1;
    let t0 = ultimo.t + (volta / 180.).max(0.3);
    m.animacao.guardar(t0, em_pe, Lugar { pos: de, giro });
    let dt = longe / n as f64 / velocidade;
    for i in 0..n {
        let k = (i as f64 + 0.5) / n as f64;
        let (frente, tras) = if i % 2 == 0 { (ESQ, DIR) } else { (DIR, ESQ) };
        let mut p = em_pe;
        p.apoio = Apoio::Andando;
        p.g[PERNA[frente]] = 22.;
        p.g[PERNA[tras]] = -14.;
        p.g[PERNA[tras] + 2] = 12.;
        p.g[PERNA[tras] + 3] = -10.;
        // o braço vai com a perna do outro lado
        p.g[BRACO[tras]] = 18.;
        p.g[BRACO[frente]] = -14.;
        m.animacao.guardar(t0 + dt * (i as f64 + 0.5), p, Lugar { pos: [de[0] + dx * k, de[1] + dy * k, de[2]], giro });
    }
    m.animacao.guardar(t0 + dt * n as f64, em_pe, Lugar { pos: [destino[0], destino[1], de[2]], giro });
    Ok(n)
}

#[cfg(test)]
mod testes {
    use super::super::corpo::TRONCO;
    use super::super::medidas::{Percentil, Sexo};
    use super::*;
    use fenkra_core::Id;

    fn homem() -> Manequim {
        Manequim::novo(Id(1), "Operador".into(), Sexo::Masculino, Percentil::P50)
    }

    #[test]
    fn entre_quadros_interpola_e_gira_pelo_lado_curto() {
        let mut a = Animacao::default();
        assert!(a.em(1.).is_none());
        let mut p = Postura::default();
        a.guardar(2., p, Lugar { pos: [100., 0., 0.], giro: -170. });
        a.guardar(0., p, Lugar { pos: [0.; 3], giro: 170. });
        p.g[TRONCO] = 40.;
        a.guardar(2.01, p, Lugar { pos: [100., 0., 0.], giro: -170. });
        assert_eq!(a.quadros.len(), 2, "quadro no mesmo tempo é trocado");
        let (q, l) = a.em(a.duracao() / 2.).unwrap();
        assert!((q.g[TRONCO] - 20.).abs() < 1e-9 && (l.pos[0] - 50.).abs() < 1e-9);
        assert!((l.giro - 180.).abs() < 1e-9, "170 → 190, passando por 180");
        assert_eq!(a.em(99.).unwrap().0, p);
    }

    /// Tronco de 0° a 80° em 8 s: 10° por segundo, vermelho acima de 60°, a partir de 6 s: 2 s no vermelho.
    #[test]
    fn tempo_no_vermelho_a_mao() {
        let mut m = homem();
        let mut p = Postura::prontas()[1].1;
        m.animacao.guardar(0., p, m.lugar);
        p.g[TRONCO] = 80.;
        m.animacao.guardar(8., p, m.lugar);
        let s = serie(&m, 800);
        assert_eq!(s.len(), 801);
        let v = tempo_no_vermelho(&s);
        assert!((v[Seg::Tronco as usize] - 2.).abs() < 0.02, "{}", v[Seg::Tronco as usize]);
        assert_eq!(v[Seg::BracoE as usize], 0.);
        assert!(s[0].indice > s[800].indice && s[0].rula <= s[800].rula);
    }

    /// 3 m com passo de 600 mm são 5 passos; a 1 m/s levam 3 s, depois de 0,3 s de saída.
    #[test]
    fn caminha_ate_o_ponto() {
        let mut m = homem();
        assert_eq!(caminhar(&mut m, [3000., 0.], 1000., 600.), Ok(5));
        assert!((m.animacao.duracao() - 3.3).abs() < 1e-9);
        assert_eq!(m.animacao.em(99.).unwrap().1.pos, [3000., 0., 0.]);
        for i in 0..=33 {
            let (p, _) = m.animacao.em(i as f64 * 0.1).unwrap();
            assert_eq!(m.dentro(p), p, "dentro dos limites");
        }
        assert!(caminhar(&mut m, [3000., 0.], 1000., 600.).is_err());
        assert!(caminhar(&mut m, [0., 0.], 0., 600.).is_err());
    }
}
