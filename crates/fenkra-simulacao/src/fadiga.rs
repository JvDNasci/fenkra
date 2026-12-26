// SPDX-License-Identifier: LGPL-2.1-or-later
//! Fadiga por curva S-N digitada, com dano acumulado de Miner (B160). Nenhuma curva vem pronta: ela
//! depende do material, do acabamento, da solda e do tamanho, e sai de ensaio ou de norma.
//!
//! As cargas do estudo variam juntas entre dois múltiplos do valor calculado. A tensão usada é a de von
//! Mises, que não tem sinal: a média entra sempre como tração, a favor da segurança.

/// Curva de tensão alternada (amplitude, MPa) por ciclos até a falha.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Curva {
    /// `[ciclos, amplitude]`, dos poucos ciclos para os muitos
    pub pontos: Vec<[f64; 2]>,
    /// abaixo do último ponto não há dano
    pub limite: bool,
    /// tensão de ruptura (MPa), para corrigir a média por Goodman; `None` = sem correção
    pub ruptura: Option<f64>,
}

/// Trecho da vida: a carga vai e volta entre dois múltiplos da calculada.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bloco {
    pub minimo: f64,
    pub maximo: f64,
    /// ciclos em cada repetição da sequência
    pub ciclos: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Erro {
    /// a curva precisa de dois pontos ou mais
    PoucosPontos,
    /// ciclos e tensões são maiores que zero
    PontoInvalido,
    /// mais ciclos pedem tensão menor
    ForaDeOrdem,
    /// a ruptura fica acima de toda a curva
    RupturaBaixa,
    SemBloco,
    BlocoInvalido,
}

pub fn verificar(c: &Curva, blocos: &[Bloco]) -> Result<(), Erro> {
    if c.pontos.len() < 2 {
        return Err(Erro::PoucosPontos);
    }
    if c.pontos.iter().flatten().any(|v| !v.is_finite() || *v <= 0.) {
        return Err(Erro::PontoInvalido);
    }
    if c.pontos.windows(2).any(|w| w[1][0] <= w[0][0] || w[1][1] >= w[0][1]) {
        return Err(Erro::ForaDeOrdem);
    }
    if c.ruptura.is_some_and(|r| !r.is_finite() || r <= c.pontos[0][1]) {
        return Err(Erro::RupturaBaixa);
    }
    if blocos.is_empty() {
        return Err(Erro::SemBloco);
    }
    if blocos.iter().any(|b| !b.minimo.is_finite() || !b.maximo.is_finite() || !b.ciclos.is_finite() || b.ciclos <= 0. || b.maximo <= b.minimo) {
        return Err(Erro::BlocoInvalido);
    }
    Ok(())
}

/// Onde a tensão caiu na curva.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zona {
    Dentro,
    /// acima do primeiro ponto (ou da ruptura): não há dado, e conta como falha
    Acima,
    /// abaixo do último ponto, sem limite declarado: a última reta continua
    Abaixo,
}

impl Curva {
    /// Ciclos até a falha na amplitude `s`, em reta no gráfico log-log. Vale para curva já verificada.
    pub fn ciclos(&self, s: f64) -> (f64, Zona) {
        let p = &self.pontos;
        if s <= 0. {
            return (f64::INFINITY, Zona::Dentro);
        }
        let (primeiro, ultimo) = (p[0], p[p.len() - 1]);
        if s > primeiro[1] * (1. + 1e-12) {
            return (0., Zona::Acima);
        }
        let abaixo = s < ultimo[1] * (1. - 1e-12);
        if abaixo && self.limite {
            return (f64::INFINITY, Zona::Dentro);
        }
        let w = p.windows(2).find(|w| s >= w[1][1]).unwrap_or(&p[p.len() - 2..]);
        let t = (s / w[0][1]).ln() / (w[1][1] / w[0][1]).ln();
        ((w[0][0].ln() + t * (w[1][0] / w[0][0]).ln()).exp(), if abaixo { Zona::Abaixo } else { Zona::Dentro })
    }
}

/// O que a fadiga diz de um ponto.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Vida {
    /// dano de uma repetição da sequência; 1 = falha
    pub dano: f64,
    /// a tensão passou do que a curva cobre
    pub acima: bool,
    /// parte da vida veio da última reta prolongada
    pub abaixo: bool,
    /// há tensão média e nenhuma ruptura para corrigi-la
    pub media_ignorada: bool,
}

impl Vida {
    /// Repetições da sequência até a falha (infinito = sem dano).
    pub fn repeticoes(&self) -> f64 {
        1. / self.dano
    }
}

/// Dano de Miner, `Σ n/N`, no ponto com tensão de von Mises `vm` sob a carga do estudo.
pub fn avaliar(vm: f64, c: &Curva, blocos: &[Bloco]) -> Vida {
    let mut v = Vida::default();
    for b in blocos {
        let alternada = vm * (b.maximo - b.minimo).abs() / 2.;
        let media = vm * (b.maximo + b.minimo).abs() / 2.;
        let s = match c.ruptura {
            // o pico também não pode passar da ruptura
            Some(r) if alternada + media >= r => f64::INFINITY,
            Some(r) => alternada / (1. - media / r),
            None => {
                v.media_ignorada |= media > 1e-9 * alternada.max(1e-300);
                alternada
            }
        };
        let (n, zona) = c.ciclos(s);
        v.acima |= zona == Zona::Acima;
        v.abaixo |= zona == Zona::Abaixo;
        v.dano += b.ciclos / n;
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;

    fn curva() -> Curva {
        Curva { pontos: vec![[1e3, 400.], [1e6, 100.]], limite: false, ruptura: None }
    }

    /// 400 → 100 MPa em três décadas. 200 MPa está no meio da reta log-log: N = 10^4,5 = 31 622,8.
    #[test]
    fn curva_em_log_log() {
        let c = curva();
        assert!((c.ciclos(200.).0 / 10f64.powf(4.5) - 1.).abs() < 1e-12);
        assert!((c.ciclos(400.).0 / 1e3 - 1.).abs() < 1e-12);
        assert!((c.ciclos(100.).0 / 1e6 - 1.).abs() < 1e-12);
        assert_eq!(c.ciclos(401.), (0., Zona::Acima));
        // 50 MPa: mais meio trecho depois do fim, 10^7,5
        let (n, z) = c.ciclos(50.);
        assert!((n / 10f64.powf(7.5) - 1.).abs() < 1e-12 && z == Zona::Abaixo);
        assert_eq!(Curva { limite: true, ..c }.ciclos(50.), (f64::INFINITY, Zona::Dentro));
    }

    /// vm = 200 MPa. Bloco 1: ±1, amplitude 200, 1000 ciclos: 1000/31 622,8 = 0,0316228.
    /// Bloco 2: ±0,5, amplitude 100, 10 000 ciclos: 0,01. Soma 0,0416228, ou 24,03 repetições.
    #[test]
    fn dano_de_miner_soma_os_blocos() {
        let b = [Bloco { minimo: -1., maximo: 1., ciclos: 1e3 }, Bloco { minimo: -0.5, maximo: 0.5, ciclos: 1e4 }];
        let v = avaliar(200., &curva(), &b);
        assert!((v.dano - 0.041_622_776_6).abs() < 1e-9, "{v:?}");
        assert!((v.repeticoes() - 24.025).abs() < 0.01);
        assert!(!v.acima && !v.abaixo && !v.media_ignorada);
    }

    /// Carga de 0 a 1 com vm = 200: alternada 100 e média 100. Com ruptura de 500, Goodman dá
    /// 100/(1 − 0,2) = 125 MPa.
    #[test]
    fn media_corrigida_por_goodman() {
        let b = [Bloco { minimo: 0., maximo: 1., ciclos: 1. }];
        let c = Curva { ruptura: Some(500.), ..curva() };
        let v = avaliar(200., &c, &b);
        assert!((v.dano * c.ciclos(125.).0 - 1.).abs() < 1e-12 && !v.media_ignorada);
        assert!(avaliar(200., &curva(), &b).media_ignorada);
        // pico na ruptura: falha
        let v = avaliar(500., &c, &b);
        assert!(v.acima && v.dano == f64::INFINITY && v.repeticoes() == 0.);
        assert_eq!(avaliar(0., &c, &b).dano, 0.);
    }

    #[test]
    fn entrada_errada_diz_o_que_e() {
        let b = [Bloco { minimo: -1., maximo: 1., ciclos: 1. }];
        let com = |p: Vec<[f64; 2]>| Curva { pontos: p, ..curva() };
        assert_eq!(verificar(&curva(), &b), Ok(()));
        assert_eq!(verificar(&com(vec![[1e3, 400.]]), &b), Err(Erro::PoucosPontos));
        assert_eq!(verificar(&com(vec![[1e3, 400.], [1e6, 0.]]), &b), Err(Erro::PontoInvalido));
        assert_eq!(verificar(&com(vec![[1e3, 100.], [1e6, 400.]]), &b), Err(Erro::ForaDeOrdem));
        assert_eq!(verificar(&Curva { ruptura: Some(300.), ..curva() }, &b), Err(Erro::RupturaBaixa));
        assert_eq!(verificar(&curva(), &[]), Err(Erro::SemBloco));
        assert_eq!(verificar(&curva(), &[Bloco { minimo: 1., maximo: 1., ciclos: 1. }]), Err(Erro::BlocoInvalido));
    }
}
