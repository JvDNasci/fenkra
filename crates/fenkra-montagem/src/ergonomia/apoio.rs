// SPDX-License-Identifier: LGPL-2.1-or-later
//! Contas diretas do corpo apoiado (B676, ADR 0169): a perna a partir do pé plantado, o braço a partir da
//! pegada e o centro de massa.
//!
//! Perna e braço são dois segmentos entre dois pontos conhecidos, então a dobra do meio sai da lei dos
//! cossenos, sem procura: o pé fica onde foi posto e a mão no ponto pedido com erro de arredondamento.

use super::corpo::{giro, sinal, Esqueleto, BRACO, DIR, ESQ, GDL, PERNA, PERNA_GIRO};
use super::medidas::Medidas;
use crate::{cross, dot, norm, sub, Placement, V3};

pub(super) fn mais(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub(super) fn vezes(a: V3, k: f64) -> V3 {
    a.map(|x| x * k)
}

pub(super) fn uni(a: V3) -> V3 {
    vezes(a, 1. / norm(a).max(1e-300))
}

/// Gira um vetor em torno de Z.
pub(super) fn no_rumo(graus: f64, v: V3) -> V3 {
    let (s, c) = graus.to_radians().sin_cos();
    [c * v[0] - s * v[1], s * v[0] + c * v[1], v[2]]
}

/// Diferença de ângulo pelo lado curto.
pub(super) fn volta_curta(d: f64) -> f64 {
    (d + 180.).rem_euclid(360.) - 180.
}

/// Separa um giro em Ry(−flexão)·Rx(abertura)·Rz(torção), a ordem das juntas de coxa e braço. As linhas são
/// os eixos do membro no sistema de quem o carrega.
fn separar(eixos: [V3; 3]) -> [f64; 3] {
    let [x, y, z] = eixos;
    [(-z[0]).atan2(z[2]), (-z[1]).clamp(-1., 1.).asin(), x[1].atan2(y[1])].map(f64::to_degrees)
}

// ------------------------------------------------------------------ pé e perna

/// Onde um pé encosta. A ponta é o eixo: o calcanhar levanta em torno dela sem a ponta sair do lugar.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pegada {
    pub ponta: V3,
    pub rumo: f64,
    /// calcanhar levantado, em graus, no mínimo
    pub erguido: f64,
    /// quanto da sola tem chão embaixo, da ponta para trás (mm)
    pub apoiado: f64,
}

/// Com o calcanhar mais alto que isto, só a ponta sustenta.
pub(super) const NA_PONTA: f64 = 20.;
/// Comprimento de sola que sobra encostado quando só a ponta sustenta (mm).
const PONTA: f64 = 60.;

impl Pegada {
    /// Pé inteiro no chão, com o meio do pé em `centro`.
    pub fn inteira(m: &Medidas, centro: V3, rumo: f64) -> Pegada {
        Pegada { ponta: mais(centro, no_rumo(rumo, [m.pe / 2., 0., 0.])), rumo, erguido: 0., apoiado: m.pe }
    }

    pub(super) fn sola(&self) -> f64 {
        if self.erguido > NA_PONTA {
            PONTA.min(self.apoiado)
        } else {
            self.apoiado
        }
    }

    /// Meio do trecho que sustenta.
    pub fn meio(&self) -> V3 {
        mais(self.ponta, no_rumo(self.rumo, [-self.sola() / 2., 0., 0.]))
    }

    /// Tornozelo com o calcanhar levantado `graus`.
    pub(super) fn tornozelo(&self, m: &Medidas, graus: f64) -> V3 {
        let (s, c) = graus.to_radians().sin_cos();
        let (a, h) = (0.75 * m.pe, m.altura_tornozelo);
        mais(self.ponta, no_rumo(self.rumo, [-a * c + h * s, 0., a * s + h * c]))
    }
}

pub(super) fn segmentos_da_perna(m: &Medidas) -> (f64, f64) {
    (m.altura_quadril - m.altura_joelho, m.altura_joelho - m.altura_tornozelo)
}

/// Junta do quadril de um lado, a partir do meio do quadril.
pub(super) fn junta_do_quadril(m: &Medidas, quadril: V3, rumo: f64, lado: usize) -> V3 {
    mais(quadril, no_rumo(rumo, [0., sinal(lado) * m.largura_quadril / 4., 0.]))
}

/// Ângulos de uma perna e quanto eles passam do permitido.
#[derive(Clone, Copy, Debug, Default)]
pub struct Perna {
    /// flexão e abertura do quadril, joelho e tornozelo
    pub g: [f64; 4],
    /// giro do quadril e inclinação do pé
    pub giro: [f64; 2],
    /// calcanhar levantado que a conta usou
    pub erguido: f64,
    /// soma do que passa dos limites (graus) com o que falta de comprimento (mm)
    pub fora: f64,
}

/// Perna que leva a ponta do pé até a pegada, com o joelho para o lado em que o pé aponta.
pub fn perna(m: &Medidas, lado: usize, quadril: V3, rumo: f64, p: &Pegada, erguido: f64) -> Perna {
    let (l1, l2) = segmentos_da_perna(m);
    let s = sinal(lado);
    let q = junta_do_quadril(m, quadril, rumo, lado);
    let frente = no_rumo(p.rumo, [1., 0., 0.]);
    let mut tornozelo = p.tornozelo(m, erguido);
    let mut r = Perna { erguido, ..Default::default() };
    let mut falta = 0.;
    // o pé tem dois giros em relação à perna; o terceiro que sobrar vira um desvio da ponta, corrigido aqui
    for _ in 0..12 {
        let v = sub(tornozelo, q);
        let longe = norm(v);
        let d = uni(v);
        let alcance = longe.clamp((l1 - l2).abs() + 1., l1 + l2 - 1e-6);
        falta = longe - alcance;
        let joelho = std::f64::consts::PI - ((l1 * l1 + l2 * l2 - alcance * alcance) / (2. * l1 * l2)).clamp(-1., 1.).acos();
        // eixo do joelho: na horizontal do pé, atravessado à linha quadril-tornozelo
        let n = uni(cross(frente, d));
        let adiante = cross(d, n);
        let c = ((l1 * l1 + alcance * alcance - l2 * l2) / (2. * l1 * alcance)).clamp(-1., 1.);
        let coxa = mais(vezes(d, c), vezes(adiante, (1. - c * c).sqrt()));
        let z = vezes(coxa, -1.);
        let x = cross(n, z);
        let [flexao, abre, torce] = separar([x, n, z].map(|e| no_rumo(-rumo, e)));
        let perna = Placement { origin: [0.; 3], rot: [x, n, z] }.then(&giro(1, joelho.to_degrees()));
        let sola = giro(2, p.rumo).then(&giro(1, erguido));
        let [sobe, vira, resto] = separar(sola.rot.map(|e| perna.dir_to_local(e)));
        r.g = [flexao, s * abre, joelho.to_degrees(), sobe];
        r.giro = [-s * torce, -s * vira];
        if resto.abs() < 0.001 {
            break;
        }
        let pe = perna.then(&giro(1, -sobe)).then(&giro(0, vira));
        tornozelo = sub(p.ponta, pe.dir([0.75 * m.pe, 0., -m.altura_tornozelo]));
    }
    let passa = |x: f64, (a, b): (f64, f64)| (a - x).max(x - b).max(0.);
    r.fora = falta.abs();
    for (i, x) in r.g.iter().enumerate() {
        let g = &GDL[PERNA[lado] + i];
        r.fora += passa(*x, (g.min, g.max));
    }
    for (x, lim) in r.giro.iter().zip(PERNA_GIRO) {
        r.fora += passa(*x, lim);
    }
    if r.fora < 1e-7 {
        r.fora = 0.;
    }
    r
}

/// O menor levantar de calcanhar que cabe nos limites, a partir de `minimo`. Quem sobe um degrau ou agacha
/// levanta o calcanhar porque o tornozelo não dobra mais.
pub fn perna_que_cabe(m: &Medidas, lado: usize, quadril: V3, rumo: f64, p: &Pegada, minimo: f64) -> Perna {
    const PASSO: f64 = 3.;
    const ATE: f64 = 75.;
    let tenta = |x: f64| perna(m, lado, quadril, rumo, p, x);
    let mut melhor = tenta(minimo);
    if melhor.fora <= 0. {
        return melhor;
    }
    let mut x = minimo;
    while x < minimo.max(0.) + ATE {
        x += PASSO;
        let r = tenta(x);
        if r.fora < melhor.fora {
            melhor = r;
        }
        if r.fora <= 0. {
            let (mut a, mut b) = (x - PASSO, r);
            for _ in 0..14 {
                let meio = tenta((a + b.erguido) / 2.);
                if meio.fora <= 0. {
                    b = meio;
                } else {
                    a = meio.erguido;
                }
            }
            return b;
        }
    }
    melhor
}

// ------------------------------------------------------------------ braço

#[derive(Clone, Copy, Debug)]
pub struct Braco {
    /// flexão, abertura e giro do ombro, e cotovelo
    pub g: [f64; 4],
    /// quanto falta (ou sobra, negativo) para a mão chegar com o braço no limite, em mm
    pub falta: f64,
    /// soma do que passa dos limites, em graus
    pub fora: f64,
    /// para que lado o cotovelo foi, em graus a partir do preferido
    pub cotovelo: f64,
    /// ângulos lidos com o braço aberto além de 90°; a leitura comum é melhor para quem pontua postura
    pub aberto: bool,
}

/// Comprimento do ombro até o meio da pegada, com o braço esticado.
pub fn alcance_do_braco(m: &Medidas) -> f64 {
    m.braco + m.antebraco + m.mao / 2.
}

/// Braço que leva o meio da pegada até o ponto, com o punho reto. O cotovelo procura cair para baixo, para
/// trás e um pouco para fora, virado `dentro` graus para a frente do corpo; `antes` é a solução do instante
/// anterior, para ele não pular de lado.
#[allow(clippy::too_many_arguments)]
pub fn braco(m: &Medidas, lado: usize, ombro: V3, tronco: &Placement, rumo: f64, alvo: V3, dentro: f64, antes: Option<&Braco>) -> Braco {
    let natural = -dentro * sinal(lado);
    let (l1, l2) = (m.braco, m.antebraco + m.mao / 2.);
    let s = sinal(lado);
    let v = sub(alvo, ombro);
    let longe = norm(v);
    let d = uni(v);
    let dobrado = (l1 * l1 + l2 * l2 + 2. * l1 * l2 * (GDL[BRACO[lado] + 3].max - 0.1).to_radians().cos()).sqrt();
    let alcance = longe.clamp(dobrado, l1 + l2 - 1e-4);
    let cotovelo = std::f64::consts::PI - ((l1 * l1 + l2 * l2 - alcance * alcance) / (2. * l1 * l2)).clamp(-1., 1.).acos();
    let c = ((l1 * l1 + alcance * alcance - l2 * l2) / (2. * l1 * alcance)).clamp(-1., 1.);
    let sen = (1. - c * c).sqrt();
    let atravessado = |p: V3| sub(p, vezes(d, dot(p, d)));
    let mut g0 = atravessado(no_rumo(rumo, [-0.5, 0.45 * s, -1.]));
    if norm(g0) < 0.05 {
        g0 = atravessado(no_rumo(rumo, [-1., 0., 0.]));
    }
    let g0 = uni(g0);
    let h0 = cross(d, g0);
    let tenta = |para: f64| {
        let (sf, cf) = para.to_radians().sin_cos();
        let lado_do_cotovelo = mais(vezes(g0, cf), vezes(h0, sf));
        let u = mais(vezes(d, c), vezes(lado_do_cotovelo, sen));
        // o antebraço dobra para o lado contrário ao do cotovelo
        let x = uni(sub(vezes(u, dot(lado_do_cotovelo, u)), lado_do_cotovelo));
        let z = vezes(u, -1.);
        let y = cross(z, x);
        let [f, a, t] = separar([x, y, z].map(|e| tronco.dir_to_local(e)));
        // o mesmo braço tem duas leituras de ângulo, e a segunda só é a natural acima da cabeça
        let outra = [volta_curta(f + 180.), if a > 0. { 180. - a } else { -180. - a }, volta_curta(t + 180.)];
        [([f, a, t], false), (outra, true)]
            .map(|([f, a, t], aberto)| {
                let g = [f, s * a, -s * t, cotovelo.to_degrees()];
                let fora: f64 = g.iter().zip(&GDL[BRACO[lado]..]).map(|(x, l)| (l.min - x).max(x - l.max).max(0.)).sum();
                Braco { g, falta: longe - alcance, fora: if fora < 1e-6 { 0. } else { fora }, cotovelo: para, aberto }
            })
            .into_iter()
            .fold(None, |m: Option<Braco>, b| Some(m.filter(|m| m.fora <= b.fora).unwrap_or(b)))
            .unwrap_or(Braco { g: [0.; 4], falta: longe - alcance, fora: f64::INFINITY, cotovelo: para, aberto: false })
    };
    let custo = |b: &Braco| b.fora * 100. + (b.cotovelo - natural).abs() + b.aberto as u8 as f64 * 200. + antes.map_or(0., |q| 0.6 * (0..4).map(|i| (b.g[i] - q.g[i]).abs()).fold(0., f64::max));
    let menor = |v: &mut dyn Iterator<Item = f64>| v.map(tenta).min_by(|a, b| custo(a).total_cmp(&custo(b)));
    if let Some(q) = antes {
        // o cotovelo volta para o lugar natural até 4° por quadro. O que manda aqui é só a distância até ele: com
        // o braço aberto perto de 90° os ângulos correm muito para pouco movimento, e quem procurasse mudar menos
        // ângulo deixaria o cotovelo fugir até o limite do ombro e saltar
        const VOLTA: f64 = 4.;
        let volta = (natural - q.cotovelo).clamp(-VOLTA, VOLTA);
        let perto = [volta, 0., 0.5, -0.5, 1., -1., 2., -2., VOLTA, -VOLTA].into_iter().map(|x| tenta(q.cotovelo + x)).filter(|b| b.fora <= 0. && !b.aberto);
        if let Some(b) = perto.min_by(|a, b| (a.cotovelo - natural).abs().total_cmp(&(b.cotovelo - natural).abs())) {
            return b;
        }
    }
    menor(&mut (-45..45).map(|k| k as f64 * 4.)).unwrap_or_else(|| tenta(0.))
}

// ------------------------------------------------------------------ equilíbrio

/// Parte do peso do corpo em cada segmento e onde fica o centro dele, a partir da junta de cima (Dempster,
/// com os ajustes de Winter; ver `procedencia.md`).
const TRONCO_E_CABECA: (f64, f64) = (0.578, 0.66);
const BRACO_CM: (f64, f64) = (0.028, 0.436);
const ANTEBRACO: (f64, f64) = (0.016, 0.43);
const MAO: f64 = 0.006;
const COXA: (f64, f64) = (0.1, 0.433);
const PERNA_CM: (f64, f64) = (0.0465, 0.433);
const PE: (f64, f64) = (0.0145, 0.5);

/// Centro de massa do corpo, no sistema em que o esqueleto está.
pub fn centro_de_massa(m: &Medidas, e: &Esqueleto) -> V3 {
    let entre = |a: V3, b: V3, k: f64| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * k);
    let mut c = [0.; 3];
    let mut soma = |peso: f64, p: V3| c = mais(c, vezes(p, peso));
    let ombros = entre(e.braco[ESQ].origin, e.braco[DIR].origin, 0.5);
    soma(TRONCO_E_CABECA.0, entre(e.quadril.origin, ombros, TRONCO_E_CABECA.1));
    for l in [ESQ, DIR] {
        soma(BRACO_CM.0, entre(e.braco[l].origin, e.antebraco[l].origin, BRACO_CM.1));
        soma(ANTEBRACO.0, entre(e.antebraco[l].origin, e.mao[l].origin, ANTEBRACO.1));
        soma(MAO, e.pega[l]);
        soma(COXA.0, entre(e.coxa[l].origin, e.perna[l].origin, COXA.1));
        soma(PERNA_CM.0, entre(e.perna[l].origin, e.pe[l].origin, PERNA_CM.1));
        soma(PE.0, entre(e.pe[l].origin, e.pe[l].point([0.75 * m.pe, 0., -m.altura_tornozelo]), PE.1));
    }
    c
}

/// Distância do ponto à borda do apoio: positiva por dentro. `None` sem três pontos fora de uma reta.
pub fn folga_do_apoio(p: [f64; 2], pontos: Vec<[f64; 2]>) -> Option<f64> {
    let c = super::relatorio::casco(pontos);
    if c.len() < 3 {
        return None;
    }
    let mut dentro = f64::INFINITY;
    let mut fora: f64 = f64::INFINITY;
    for i in 0..c.len() {
        let (a, b) = (c[i], c[(i + 1) % c.len()]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = (dx * dx + dy * dy).max(1e-12);
        dentro = dentro.min((dx * (p[1] - a[1]) - dy * (p[0] - a[0])) / l2.sqrt());
        let k = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0., 1.);
        fora = fora.min((p[0] - a[0] - dx * k).hypot(p[1] - a[1] - dy * k));
    }
    Some(if dentro >= 0. { dentro } else { -fora })
}

#[cfg(test)]
mod testes {
    use super::super::corpo::{self, Postura};
    use super::*;

    /// O peso das partes fecha em 1 e, de pé com tudo a zero, o centro fica no meio do corpo:
    /// 0,578 × (899 + 0,66 × 540) = 725,6 do tronco e da cabeça, mais braços e pernas à mão.
    #[test]
    fn centro_de_massa_de_pe_a_mao() {
        let total = TRONCO_E_CABECA.0 + 2. * (BRACO_CM.0 + ANTEBRACO.0 + MAO + COXA.0 + PERNA_CM.0 + PE.0);
        assert!((total - 1.).abs() < 1e-12, "{total}");
        let m = Medidas::default();
        let c = centro_de_massa(&m, &corpo::esqueleto(&m, &Postura::default()));
        let z = 0.578 * (899. + 0.66 * 540.)
            + 2. * (0.028 * (1439. - 0.436 * 335.) + 0.016 * (1104. - 0.43 * 267.) + 0.006 * 740.5 + 0.1 * (899. - 0.433 * 408.) + 0.0465 * (491. - 0.433 * 418.) + 0.0145 * 36.5);
        assert!((c[2] - z).abs() < 1e-6, "{} e {z}", c[2]);
        assert!(c[1].abs() < 1e-9 && c[0] > 0. && c[0] < 10.);
    }

    /// Perna e braço calculados, postos no esqueleto, voltam ao ponto pedido.
    #[test]
    fn perna_e_braco_chegam_no_ponto() {
        let m = Medidas::default();
        for l in [ESQ, DIR] {
            for (avanca, sobe, rumo_do_pe, quadril) in [(200., 0., 10., 850.), (-250., 0., 0., 840.), (320., 400., -15., 1050.), (260., 0., 25., 560.)] {
                let p = Pegada::inteira(&m, [avanca, sinal(l) * 95., sobe], rumo_do_pe);
                let h = [0., 0., quadril];
                let r = perna_que_cabe(&m, l, h, 5., &p, 0.);
                assert_eq!(r.fora, 0., "lado {l}, {avanca}: {r:?}");
                let mut q = Postura { quadril: Some(quadril), ..Default::default() };
                q.g[PERNA[l]..PERNA[l] + 4].copy_from_slice(&r.g);
                q.giro_perna[l] = r.giro;
                let e = corpo::esqueleto(&m, &q).no_mundo(&giro(2, 5.));
                let ponta = e.pe[l].point([0.75 * m.pe, 0., -m.altura_tornozelo]);
                assert!(norm(sub(ponta, p.ponta)) < 0.05, "lado {l}, {avanca}: {ponta:?} e {:?}", p.ponta);
            }
            for alvo in [[450., 0., 1100.], [200., 300., 1000.], [500., -100., 1600.], [-150., 250., 950.]] {
                let alvo = [alvo[0], sinal(l) * alvo[1], alvo[2]];
                let mut q = Postura::default();
                q.g[0] = 12.;
                let e = corpo::esqueleto(&m, &q);
                let b = braco(&m, l, e.braco[l].origin, &e.tronco, 0., alvo, 0., None);
                assert!(b.fora == 0. && b.falta.abs() < 1e-9, "{alvo:?}: {b:?}");
                q.g[BRACO[l]..BRACO[l] + 4].copy_from_slice(&b.g);
                let pega = corpo::esqueleto(&m, &q).pega[l];
                assert!(norm(sub(pega, alvo)) < 0.05, "{alvo:?} e {pega:?}");
            }
        }
    }

    #[test]
    fn folga_dentro_e_fora_do_apoio() {
        let quadrado = vec![[0., 0.], [100., 0.], [100., 100.], [0., 100.]];
        assert_eq!(folga_do_apoio([50., 30.], quadrado.clone()), Some(30.));
        assert!((folga_do_apoio([103., 104.], quadrado).unwrap() + 5.).abs() < 1e-9);
        assert_eq!(folga_do_apoio([0., 0.], vec![[0., 0.], [1., 0.]]), None);
    }
}
