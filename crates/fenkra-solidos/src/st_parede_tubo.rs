// SPDX-License-Identifier: LGPL-2.1-or-later
//! Parede do tubo onde a solda pega (B631): plastificação da face, puncionamento e largura efetiva.
//!
//! Fórmulas do capítulo K da AISC 360 (fontes, itens e páginas em `procedencia.md`), escritas com os
//! nossos nomes: `B`, `H`, `t` do tubo que recebe; `bb`, `hb`, `tb` do que chega; β = bb/B;
//! η = (hb/sen θ)/B. Só o que as fontes cobrem é calculado; o resto sai com o motivo. Pré-dimensionamento:
//! quem aprova é o engenheiro. Unidades: N, mm, MPa (as funções servem em qualquer sistema coerente).

/// Módulo de elasticidade usado no limite de esbeltez (MPa).
const E: f64 = 200_000.;

/// O tubo que recebe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Banzo {
    /// largura da face soldada, altura da parede lateral e espessura
    Retangular { b: f64, h: f64, t: f64 },
    Redondo { d: f64, t: f64 },
}

/// O que chega na face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pe {
    /// largura atravessada na face, altura no sentido do tubo que recebe, parede e sen θ
    Tubo { bb: f64, hb: f64, tb: f64, sen: f64, redondo: bool },
    /// chapa atravessada: largura `bp` e espessura `tp`
    Chapa { bp: f64, tp: f64 },
}

/// Esforços na face: força normal (compressão positiva), momentos no plano e fora dele, e a tensão do
/// tubo que recebe como fração do escoamento (`u`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Esforco {
    pub p: f64,
    pub m_no_plano: f64,
    pub m_fora: f64,
    pub u: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Parede {
    /// soma linear das três parcelas; `None` quando nada pôde ser calculado
    pub aproveitamento: Option<f64>,
    /// o estado limite que manda na parcela maior
    pub manda: String,
    pub conta: String,
    /// o que não foi verificado
    pub falta: Option<String>,
}

impl Parede {
    pub fn reprovada(&self) -> bool {
        self.aproveitamento.is_some_and(|u| u > 1.)
    }

    pub fn nao_verificada(motivo: impl Into<String>) -> Parede {
        Parede { aproveitamento: None, manda: String::new(), conta: String::new(), falta: Some(motivo.into()) }
    }
}

/// Largura efetiva da parede do tubo que chega: 10/(B/t) · (Fy t)/(Fyb tb) · bb, no máximo bb.
pub fn largura_efetiva(b: f64, t: f64, fy: f64, bb: f64, tb: f64, fyb: f64) -> f64 {
    (10. / (b / t) * (fy * t) / (fyb * tb) * bb).min(bb)
}

/// Força que o tubo que chega leva contando só a largura efetiva: área `tb (2hb + 2be − 4tb)`.
pub fn area_efetiva(hb: f64, be: f64, tb: f64) -> f64 {
    tb * (2. * hb + 2. * be - 4. * tb)
}

/// Momento no plano do tubo que chega, com a largura efetiva: `Fyb [Zb − (1 − be/bb) bb hb tb / sen θ]`.
pub fn momento_com_largura_efetiva(fyb: f64, zb: f64, be: f64, bb: f64, hb: f64, tb: f64, sen: f64) -> f64 {
    fyb * (zb - (1. - be / bb) * bb * hb * tb / sen)
}

/// Plastificação da face sob força normal (resistência da norma, sem o φ, que aqui é 1,0), já dividida
/// por sen θ.
pub fn plastificacao_axial(fy: f64, t: f64, beta: f64, eta: f64, qf: f64, sen: f64) -> f64 {
    fy * t * t * (2. * eta / (1. - beta) + 4. / (1. - beta).sqrt()) * qf / sen
}

/// Plastificação da face sob momento no plano (φ = 1,0).
pub fn plastificacao_no_plano(fy: f64, t: f64, hb: f64, beta: f64, eta: f64, qf: f64, sen: f64) -> f64 {
    fy * t * t * (hb / sen) * (1. / (2. * eta) + 2. / (1. - beta).sqrt() + eta / (1. - beta)) * qf
}

/// Plastificação da face sob momento fora do plano (φ = 1,0).
pub fn plastificacao_fora(fy: f64, t: f64, b: f64, bb: f64, hb: f64, qf: f64) -> f64 {
    let beta = bb / b;
    fy * t * t * (0.5 * hb * (1. + beta) / (1. - beta) + (2. * b * bb * (1. + beta) / (1. - beta)).sqrt()) * qf
}

/// Verifica a face. `fy` vale para os dois aços.
pub fn verificar(banzo: Banzo, pe: Pe, e: Esforco, fy: f64) -> Parede {
    if fy > 360. {
        return Parede::nao_verificada("escoamento acima de 360 MPa, fora da validade das fórmulas");
    }
    match banzo {
        Banzo::Retangular { b, h, t } => retangular(b, h, t, pe, e, fy),
        Banzo::Redondo { d, t } => redondo(d, t, pe, e, fy),
    }
}

/// Parcela: (solicitação, resistência de cálculo, estado limite).
struct Parcela(f64, f64, &'static str);

fn somar(parcelas: Vec<Parcela>, dados: String, falta: Option<String>) -> Parede {
    let u: f64 = parcelas.iter().map(|p| p.0 / p.1).sum();
    let manda = parcelas.iter().max_by(|a, b| (a.0 / a.1).total_cmp(&(b.0 / b.1))).map_or(String::new(), |p| p.2.to_string());
    let contas: Vec<String> = parcelas.iter().map(|p| format!("{}: {:.0} / {:.0} = {:.3}", p.2, p.0, p.1, p.0 / p.1)).collect();
    Parede { aproveitamento: (!parcelas.is_empty()).then_some(u), manda, conta: format!("{dados}; {}; soma {u:.3}", contas.join("; ")), falta }
}

/// O menor entre os estados limites de uma mesma solicitação.
fn menor(solicitacao: f64, opcoes: &[(f64, &'static str)]) -> Option<Parcela> {
    opcoes.iter().min_by(|a, b| a.0.total_cmp(&b.0)).map(|(rd, nome)| Parcela(solicitacao, *rd, *nome))
}

fn retangular(b: f64, h: f64, t: f64, pe: Pe, e: Esforco, fy: f64) -> Parede {
    if b / t > 35. || h / t > 35. {
        return Parede::nao_verificada(format!("parede esbelta (B/t = {:.0}, H/t = {:.0}, limite 35)", b / t, h / t));
    }
    let g = b / (2. * t);
    match pe {
        Pe::Tubo { redondo: true, .. } => Parede::nao_verificada("tubo redondo em face plana: sem fórmula aqui"),
        Pe::Tubo { bb, hb, tb, sen, .. } => {
            let beta = bb / b;
            if sen < 0.4999 {
                return Parede::nao_verificada("ângulo entre os tubos abaixo de 30°");
            }
            if !(0.5..=2.0).contains(&(hb / bb)) {
                return Parede::nao_verificada(format!("proporção do tubo que chega (H/B = {:.2}) fora de 0,5 a 2", hb / bb));
            }
            if beta < 0.25 {
                return Parede::nao_verificada(format!("β = {beta:.2} abaixo de 0,25"));
            }
            if beta > 1.001 {
                return Parede::nao_verificada("o tubo que chega é mais largo que a face");
            }
            let esbeltez = bb.max(hb) / tb;
            let limite = if e.p > 0. { (1.25 * (E / fy).sqrt()).min(35.) } else { 35. };
            if esbeltez > limite {
                return Parede::nao_verificada(format!("parede do tubo que chega esbelta ({esbeltez:.0}, limite {limite:.0})"));
            }
            let qf = if e.p < 0. { 1. } else { (1.3 - 0.4 * e.u / beta).min(1.) };
            if qf <= 0. {
                return Parede::nao_verificada("o tubo que recebe está tensionado demais para a fórmula");
            }
            let eta = hb / sen / b;
            let be = largura_efetiva(b, t, fy, bb, tb, fy);
            // puncionamento: só quando a geometria deixa a face rasgar entre as paredes laterais
            let punciona = beta <= 1. - 1. / g && (beta >= 0.85 || b / t < 10.);
            let beop = (5. * beta / g).min(beta);
            let punc = 0.95 * 0.6 * fy * t * b * (2. * eta + 2. * beop) / sen;
            let dados = format!("face {b:.1} × parede {t:.2}, tubo {bb:.1} × {hb:.1} × {tb:.2}, β = {beta:.3}, η = {eta:.3}, Qf = {qf:.3}, largura efetiva {be:.1} mm");
            let mut axial = vec![];
            if punciona {
                axial.push((punc, "puncionamento da face"));
            }
            if beta >= 0.85 {
                axial.push((0.95 * fy * area_efetiva(hb, be, tb), "largura efetiva do tubo que chega"));
            }
            let mut parcelas = vec![];
            if beta <= 0.85 {
                axial.push((plastificacao_axial(fy, t, beta, eta, qf, sen), "plastificação da face"));
                parcelas.extend(menor(e.p.abs(), &axial));
                if e.m_no_plano > 0. {
                    parcelas.push(Parcela(e.m_no_plano, plastificacao_no_plano(fy, t, hb, beta, eta, qf, sen), "plastificação (momento no plano)"));
                }
                if e.m_fora > 0. {
                    parcelas.push(Parcela(e.m_fora, plastificacao_fora(fy, t, b, bb, hb, qf), "plastificação (momento fora do plano)"));
                }
                somar(parcelas, dados, None)
            } else {
                parcelas.extend(menor(e.p.abs(), &axial));
                somar(parcelas, dados, Some(format!("β = {beta:.2} acima de 0,85: falta a parede lateral do tubo que recebe (e os momentos)")))
            }
        }
        Pe::Chapa { bp, tp } => {
            let beta = bp / b;
            if !(0.25..1.).contains(&beta) {
                return Parede::nao_verificada(format!("chapa com β = {beta:.2}, fora de 0,25 a 1"));
            }
            let eta = tp / b;
            let qf = if e.p < 0. { 1. } else { (1.3 - 0.4 * e.u / beta).min(1.) };
            if qf <= 0. {
                return Parede::nao_verificada("o tubo que recebe está tensionado demais para a fórmula");
            }
            let bep = (10. * bp / (b / t)).min(bp);
            let mut op = vec![
                (plastificacao_axial(fy, t, beta, eta, qf, 1.), "plastificação da face"),
                (0.95 * (10. / (b / t) * fy * t * bp).min(fy * tp * bp), "largura efetiva da chapa"),
            ];
            if beta <= 1. - 1. / g && bp <= b - 2. * t {
                op.push((0.95 * 0.6 * fy * t * (2. * tp + 2. * bep), "puncionamento da face"));
            }
            let falta = (e.m_no_plano + e.m_fora > 0.01 * fy * t * t * bp).then(|| "momento na chapa soldada na face não verificado".to_string());
            somar(menor(e.p.abs(), &op).into_iter().collect(), format!("face {b:.1} × parede {t:.2}, chapa {bp:.1} × {tp:.2}, β = {beta:.3}, Qf = {qf:.3}"), falta)
        }
    }
}

fn redondo(d: f64, t: f64, pe: Pe, e: Esforco, fy: f64) -> Parede {
    let Pe::Tubo { bb: db, sen, redondo: true, tb, .. } = pe else {
        return Parede::nao_verificada("só tubo redondo soldado em tubo redondo tem fórmula aqui");
    };
    let beta = db / d;
    if d / t > 50. || db / tb > 50. {
        return Parede::nao_verificada("parede esbelta (D/t acima de 50)");
    }
    if !(beta > 0.2 && beta <= 1.001) {
        return Parede::nao_verificada(format!("β = {beta:.2} fora de 0,2 a 1"));
    }
    if sen < 0.4999 {
        return Parede::nao_verificada("ângulo entre os tubos abaixo de 30°");
    }
    let g = d / (2. * t);
    let qf = if e.p < 0. { 1. } else { 1. - 0.3 * e.u * (1. + e.u) };
    if qf <= 0. {
        return Parede::nao_verificada("o tubo que recebe está tensionado demais para a fórmula");
    }
    let punciona = beta <= 1. - 1. / g;
    let f2 = fy * t * t;
    let mut axial = vec![(0.90 * f2 * (3.1 + 15.6 * beta * beta) * g.powf(0.2) * qf / sen, "plastificação da parede")];
    let mut ip = vec![(0.90 * 5.39 * f2 * g.sqrt() * beta * db * qf / sen, "plastificação (momento no plano)")];
    let mut op = vec![(0.90 * f2 * db * 3.0 / (1. - 0.81 * beta) * qf / sen, "plastificação (momento fora do plano)")];
    if punciona {
        let c = 0.95 * 0.6 * fy * t;
        axial.push((c * std::f64::consts::PI * db * (1. + sen) / (2. * sen * sen), "puncionamento da parede"));
        ip.push((c * db * db * (1. + 3. * sen) / (4. * sen * sen), "puncionamento (momento no plano)"));
        op.push((c * db * db * (3. + sen) / (4. * sen * sen), "puncionamento (momento fora do plano)"));
    }
    let parcelas = [(e.p.abs(), axial), (e.m_no_plano, ip), (e.m_fora, op)].into_iter().filter(|x| x.0 > 0.).filter_map(|x| menor(x.0, &x.1)).collect();
    somar(parcelas, format!("tubo {d:.1} × {t:.2} com {db:.1}, β = {beta:.3}, Qf = {qf:.3}"), None)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn perto(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol * b.abs(), "{a} contra {b}");
    }

    /// Exemplo publicado (Steel Tube Institute, "Deep Dive into HSS Shear and Moment Connection
    /// Examples", jan. 2023, p. 7 e 9): HSS8x6x5/16 num HSS10x6x3/8, em polegadas e ksi.
    #[test]
    fn largura_efetiva_do_exemplo_publicado() {
        let be = largura_efetiva(6., 0.349, 50., 6., 0.291, 50.);
        perto(be, 4.19, 2e-3);
        perto(area_efetiva(8., be, 0.291), 6.75, 2e-3);
        perto(0.95 * momento_com_largura_efetiva(50., 20.6, be, 6., 8., 0.291, 1.), 778., 3e-3);
    }

    const BANZO: Banzo = Banzo::Retangular { b: 100., h: 100., t: 3. };
    const PE: Pe = Pe::Tubo { bb: 50., hb: 50., tb: 3., sen: 1., redondo: false };

    fn so(p: f64, ip: f64, fora: f64) -> Esforco {
        Esforco { p, m_no_plano: ip, m_fora: fora, u: 0. }
    }

    /// Conta à mão: β = η = 0,5, Fy t² = 2250 N.
    #[test]
    fn face_de_tubo_quadrado_a_mao() {
        // força: 2250 × (2 + 4/√0,5) = 17228 N
        let r = verificar(BANZO, PE, so(-17228., 0., 0.), 250.);
        perto(r.aproveitamento.unwrap(), 1., 1e-3);
        assert_eq!(r.manda, "plastificação da face");
        // momento no plano: 2250 × 50 × (1 + 2/√0,5 + 1) = 543198 N·mm
        perto(verificar(BANZO, PE, so(0., 543198., 0.), 250.).aproveitamento.unwrap(), 1., 1e-3);
        // fora do plano: 2250 × (75 + √30000) = 558461 N·mm
        perto(verificar(BANZO, PE, so(0., 0., 558461.), 250.).aproveitamento.unwrap(), 1., 1e-3);
        assert!(verificar(BANZO, PE, so(-20000., 0., 0.), 250.).reprovada());
        // cada uma passa sozinha e a soma reprova
        assert!(verificar(BANZO, PE, so(-9000., 300000., 0.), 250.).reprovada());
        // compressão com o tubo que recebe tensionado perde resistência
        let cheio = verificar(BANZO, PE, Esforco { p: 17228., m_no_plano: 0., m_fora: 0., u: 0.6 }, 250.);
        perto(cheio.aproveitamento.unwrap(), 1. / (1.3 - 0.4 * 0.6 / 0.5), 1e-3);
    }

    #[test]
    fn fora_da_validade_nao_aprova() {
        let fina = Banzo::Retangular { b: 100., h: 100., t: 2. };
        let r = verificar(fina, PE, so(100., 0., 0.), 250.);
        assert!(r.aproveitamento.is_none() && r.falta.is_some(), "{r:?}");
        let largo = Pe::Tubo { bb: 90., hb: 90., tb: 3., sen: 1., redondo: false };
        assert!(verificar(BANZO, largo, so(100., 0., 0.), 250.).falta.is_some());
        assert!(verificar(BANZO, PE, so(100., 0., 0.), 400.).aproveitamento.is_none());
    }
}
