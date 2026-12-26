// SPDX-License-Identifier: LGPL-2.1-or-later
//! Volume varrido por um corpo rígido que passa por uma lista de posições (B122).
//!
//! Peça convexa: entre duas posições seguidas vai o casco convexo das duas, e o envelope é a união dos
//! cascos. Em linha reta isso é exato. Num giro a corda corta o arco, e a diferença é a flecha.
//!
//! Peça com reentrância: o casco taparia a reentrância, então o envelope é a união das próprias posições.
//! Entre duas posições sobram degraus de até metade do passo. As duas diferenças saem em [`Varrido::erro`].

use crate::booleana::{entrada, para_malha};
use crate::{add, mul, norma, sub, Erro, Malha, V3};
use manifold_rust::linalg::Vec3;
use manifold_rust::manifold::Manifold;
use manifold_rust::types::{Error, OpType};

/// Teto de triângulos somados de todas as posições: acima disso a união leva minutos.
pub const LIMITE_TRIANGULOS: usize = 600_000;

#[derive(Clone, Debug)]
pub struct Varrido {
    pub malha: Malha,
    /// quanto o envelope pode se afastar do verdadeiro por causa da amostragem (mm)
    pub erro: f64,
}

fn pontos(m: &Manifold) -> Vec<Vec3> {
    let g = m.get_mesh_gl64(0);
    g.vert_properties.chunks_exact(g.num_prop as usize).map(|p| Vec3::new(p[0], p[1], p[2])).collect()
}

fn casco(p: &[Vec3]) -> Result<Manifold, Erro> {
    let c = Manifold::hull(p);
    match c.status() {
        Error::NoError => Ok(c),
        e => Err(Erro::Operacao(format!("o casco convexo falhou: {e:?}"))),
    }
}

/// O corpo é convexo? O casco dele não ganha volume.
fn convexo(m: &Manifold) -> Result<bool, Erro> {
    let v = m.volume();
    Ok(casco(&pontos(m))?.volume() - v <= 1e-6 * v)
}

/// Cantos da caixa do corpo em cada posição. O andar de um ponto rígido é o módulo de uma conta linear
/// nele, então o maior andar dentro da caixa está num canto.
fn cantos(m: &Malha, poses: &[[f64; 12]]) -> Vec<[V3; 8]> {
    let (lo, hi) = m.caixa().unwrap_or_default();
    let c: [V3; 8] = std::array::from_fn(|i| std::array::from_fn(|e| if i >> e & 1 == 1 { hi[e] } else { lo[e] }));
    poses.iter().map(|p| c.map(|x| crate::cena::aplicar(p, x))).collect()
}

/// Maior andar de um ponto entre duas posições seguidas.
fn passo(c: &[[V3; 8]]) -> f64 {
    c.windows(2).flat_map(|w| (0..8).map(move |i| norma(sub(w[1][i], w[0][i])))).fold(0., f64::max)
}

/// Flecha do trecho entre duas posições: um quarto da que se mede com o dobro do passo.
fn flecha(c: &[[V3; 8]]) -> f64 {
    c.windows(3).flat_map(|w| (0..8).map(move |i| norma(sub(w[1][i], mul(add(w[0][i], w[2][i]), 0.5))) / 4.)).fold(0., f64::max)
}

/// Envelope de `corpos`, cada um com as suas posições (matrizes 3x4 por linhas, na ordem do curso).
pub fn varrer(corpos: &[(&Malha, Vec<[f64; 12]>)]) -> Result<Varrido, Erro> {
    let total: usize = corpos.iter().map(|(m, p)| m.tris.len() * p.len()).sum();
    if total > LIMITE_TRIANGULOS {
        return Err(Erro::Operacao("o envelope passa do limite de triângulos: use menos posições ou uma precisão mais folgada".into()));
    }
    let mut partes: Vec<Manifold> = Vec::new();
    let mut erro = 0f64;
    for (m, poses) in corpos {
        // cada casca solta da peça é tratada sozinha: duas caixas separadas são convexas uma a uma
        for casca in m.soldada().componentes() {
            // casca virada para dentro é o vazio interno da peça: a de fora já cobre
            if casca.volume() <= 0. {
                continue;
            }
            let c = cantos(&casca, poses);
            let base = entrada(&casca, "a peça que se move")?;
            let lugares = poses.iter().map(|p| entrada(&casca.transformada(p), "a peça que se move")).collect::<Result<Vec<_>, _>>()?;
            if lugares.len() > 1 && convexo(&base)? {
                erro = erro.max(flecha(&c));
                let nuvens: Vec<Vec<Vec3>> = lugares.iter().map(pontos).collect();
                for w in nuvens.windows(2) {
                    partes.push(casco(&[w[0].as_slice(), w[1].as_slice()].concat())?);
                }
            } else {
                erro = erro.max(passo(&c) / 2.);
                partes.extend(lugares);
            }
        }
    }
    if partes.is_empty() {
        return Err(Erro::Operacao("nenhuma peça para varrer".into()));
    }
    // une em pares, como uma chave de torneio: os operandos ficam pequenos por mais tempo
    while partes.len() > 1 {
        partes = partes.chunks(2).map(|p| if let [a, b] = p { a.union(b) } else { p[0].clone() }).collect();
    }
    let r = Manifold::batch_boolean(&partes, OpType::Add).simplify(0.);
    if r.status() != Error::NoError {
        return Err(Erro::Operacao(format!("a união das posições falhou: {:?}", r.status())));
    }
    Ok(Varrido { malha: para_malha(&r), erro })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::booleana::{booleana, OpMalha};
    use crate::teste::caixa;

    fn desloc(d: V3) -> [f64; 12] {
        [1., 0., 0., d[0], 0., 1., 0., d[1], 0., 0., 1., d[2]]
    }

    fn giro_z(g: f64) -> [f64; 12] {
        let (s, c) = g.to_radians().sin_cos();
        [c, -s, 0., 0., s, c, 0., 0., 0., 0., 1., 0.]
    }

    #[test]
    fn caixa_em_linha_reta_e_exata_com_poucas_posicoes() {
        // 10 x 20 x 30 correndo 50 em X: 60 x 20 x 30 = 36000
        let m = caixa([10., 20., 30.]);
        let poses = (0..=2).map(|i| desloc([25. * i as f64, 0., 0.])).collect();
        let r = varrer(&[(&m, poses)]).unwrap();
        assert!((r.malha.volume() - 36000.).abs() < 1e-6, "{}", r.malha.volume());
        let (lo, hi) = r.malha.caixa().unwrap();
        assert!(norma(lo) < 1e-9 && norma(sub(hi, [60., 20., 30.])) < 1e-9, "{lo:?} {hi:?}");
        assert!(r.erro < 1e-12, "em linha reta não há flecha");
        assert!(r.malha.diagnostico().estanque());
    }

    #[test]
    fn barra_girando_um_quarto_de_volta() {
        // barra de 100 x 10 x 5 com o canto na origem, girando 90 graus. A ponta fica em raio
        // R = raiz(100² + 10²) = 100,4988 e varre de atan(10/100) = 5,71° a 95,71°, passando por 90°:
        // Y chega a R. Em X o maior é o começo, 100, e o canto (0, 10) termina em X = -10.
        // Área: setor do raio R, 90° = pi R²/4, mais a barra do começo abaixo de 5,71° (triângulo de
        // 100 x 10 / 2 = 500) e a do fim acima de 95,71° (outros 500): 7932,72 + 1000 = 8932,72
        let m = caixa([100., 10., 5.]);
        let r = varrer(&[(&m, (0..=90).map(|g| giro_z(g as f64)).collect())]).unwrap();
        let raio = 10100f64.sqrt();
        let (lo, hi) = r.malha.caixa().unwrap();
        assert!((lo[0] + 10.).abs() < 1e-6 && (hi[0] - 100.).abs() < 1e-6, "{lo:?} {hi:?}");
        assert!(lo[1].abs() < 1e-6 && (hi[1] - raio).abs() < 0.02);
        // flecha de 1°: R (1 - cos 0,5°) = 0,0038 mm
        assert!((r.erro - 0.00383).abs() < 2e-4, "{}", r.erro);
        let area = std::f64::consts::PI * 10100. / 4. + 1000.;
        // os 90 segmentos entre corda e arco somam R² × 90 × (1°)³ / 12 = 0,40 mm²
        assert!((r.malha.volume() / 5. - area).abs() < 0.6, "{} e {area}", r.malha.volume() / 5.);
    }

    #[test]
    fn peca_com_reentrancia_nao_e_tapada() {
        // U de 30 x 30 x 10 com rasgo de 10 x 20 aberto em cima, andando 40 em Y (na direção do rasgo):
        // o rasgo continua livre de y = 50 a y = 70, ou seja 30 x 70 x 10 - 10 x 20 x 10 = 19000
        let mut rasgo = caixa([10., 20., 10.]);
        rasgo.pos.iter_mut().for_each(|p| *p = add(*p, [10., 10., 0.]));
        let u = booleana(&caixa([30., 30., 10.]), &rasgo, OpMalha::Subtrair).unwrap();
        let r = varrer(&[(&u, (0..=8).map(|i| desloc([0., 5. * i as f64, 0.])).collect())]).unwrap();
        assert!((r.malha.volume() - 19000.).abs() < 1e-3, "{}", r.malha.volume());
        assert!((r.erro - 2.5).abs() < 1e-9, "metade do passo de 5 mm");
    }

    #[test]
    fn conta_grande_demais_diz_o_que_fazer() {
        let m = caixa([1., 1., 1.]);
        let e = varrer(&[(&m, vec![desloc([0.; 3]); LIMITE_TRIANGULOS / 12 + 1])]).unwrap_err();
        assert!(e.to_string().contains("menos posições"));
    }
}
