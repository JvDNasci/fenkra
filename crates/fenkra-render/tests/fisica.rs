// SPDX-License-Identifier: LGPL-2.1-or-later
//! Cenas com resposta conhecida.

use fenkra_render::bsdf::fresnel;
use fenkra_render::filme::{self, Pose};
use fenkra_render::imagem::{imagem, ladrilho, Acumulador, Revelacao};
use fenkra_render::luz::{Ambiente, Luz};
use fenkra_render::saida::Sequencia;
use fenkra_render::tracador::{Ajustes, Preparada};
use fenkra_render::*;
use std::f32::consts::PI;
use std::sync::Arc;

/// Esfera de raio `r` na origem, com normais lisas.
fn esfera(r: f32) -> Arc<Malha> {
    let (m, n) = (96u32, 48u32);
    let (mut p, mut t) = (vec![], vec![]);
    for j in 0..=n {
        let a = PI * j as f32 / n as f32;
        for i in 0..=m {
            let b = 2. * PI * i as f32 / m as f32;
            p.push(Vec3::new(a.sin() * b.cos(), a.sin() * b.sin(), a.cos()));
        }
    }
    for j in 0..n {
        for i in 0..m {
            let k = j * (m + 1) + i;
            t.push([k, k + m + 1, k + m + 2]);
            t.push([k, k + m + 2, k + 1]);
        }
    }
    let pos = p.iter().map(|v| *v * r).collect();
    Malha::nova(pos, p, t)
}

fn cena(material: Material) -> Cena {
    Cena {
        objetos: vec![Objeto { malha: esfera(10.), posicao: Affine3A::IDENTITY, material: 0, chave: 1 }],
        materiais: vec![material],
        camera: Camera::olhando(Vec3::new(0., -100., 0.), Vec3::ZERO, Vec3::Z, 0.3),
        ..Default::default()
    }
}

fn centro(c: Cena, amostras: u32) -> Vec3 {
    let p = Preparada::nova(c);
    let mut ac = Acumulador::novo(9, 9);
    ac.somar(&p, &Ajustes { rebatidas: 12, ..Default::default() }, amostras, 2, &|| false);
    ac.media(4, 4)
}

/// Forno branco: esfera que reflete tudo dentro de um ambiente de radiância 1 some no fundo.
#[test]
fn forno_branco_conserva_energia() {
    let fosco = Material { cor: Vec3::ONE, especular: 0., ..Default::default() };
    let espelho = Material { cor: Vec3::ONE, metal: 1., rugosidade: 0., ..Default::default() };
    let vidro = Material { cor: Vec3::ONE, transparencia: 1., rugosidade: 0., ..Default::default() };
    for (nome, m, tol) in [("fosco", fosco, 0.02), ("espelho", espelho, 0.02), ("vidro", vidro, 0.03)] {
        let mut c = cena(m);
        c.ambiente = Arc::new(Ambiente::Liso(Vec3::ONE));
        let v = centro(c, 600);
        assert!((v - Vec3::ONE).abs().max_element() < tol, "{nome}: {v}");
    }
}

/// Esfera difusa sob luz pontual: radiância = albedo/π × I × cos θ / d². O centro da imagem vê o
/// ponto (0, −10, 0), normal −Y; a luz em (0, −30, 0) está a 20 mm, θ = 0, I = 400:
/// 0,6/π × 400/400 = 0,19099. A câmera é fechada porque a conta vale para um ponto: com o ângulo das
/// outras cenas cada ponto da imagem cobre 3 mm da esfera e a média já cai 7%.
#[test]
fn luz_pontual_bate_com_a_conta() {
    let mut c = cena(Material { cor: Vec3::splat(0.6), especular: 0., ..Default::default() });
    c.camera = Camera::olhando(Vec3::new(0., -100., 0.), Vec3::ZERO, Vec3::Z, 0.02);
    c.luzes.push(Luz::Ponto { pos: Vec3::new(0., -30., 0.), intensidade: Vec3::splat(400.), raio: 0. });
    let v = centro(c, 64).x;
    assert!((v - 0.6 / PI).abs() < 0.002, "{v}");
}

/// Painel quadrado paralelo ao chão: o fator de vista de um elemento sob o centro é a soma de quatro
/// retângulos de canto. Para lado 2a a altura h, com X = a/h, cada um vale
/// (1/2π)·[X/√(1+X²)·atan(X/√(1+X²))·2], e a irradiância é E = π·L·F. Com a = h = 1: X = 1,
/// cada canto = (1/π)·0,70711·atan(0,70711) = 0,13853; F = 0,55411; E = π·F = 1,7408.
/// Com um disco que tampa metade do céu (um plano cobrindo o lado x>0), a sombra é a metade.
#[test]
fn sombra_de_painel_bate_com_a_solucao() {
    let painel = Luz::Area { centro: Vec3::Z, u: Vec3::X, v: -Vec3::Y, radiancia: Vec3::ONE };
    let mut c = Cena { luzes: vec![painel], ..Default::default() };
    let aberta = Preparada::nova(c.clone()).irradiancia(Vec3::ZERO, Vec3::Z, 40000);
    assert!((aberta - 1.7408).abs() < 0.02, "{aberta}");
    // anteparo a meia altura cobrindo x > 0: metade do painel some (simetria)
    let v = vec![Vec3::new(0., -9., 0.5), Vec3::new(9., -9., 0.5), Vec3::new(9., 9., 0.5), Vec3::new(0., 9., 0.5)];
    c.objetos.push(Objeto { malha: Malha::nova(v, vec![], vec![[0, 1, 2], [0, 2, 3]]), posicao: Affine3A::IDENTITY, material: 0, chave: 1 });
    let meia = Preparada::nova(c).irradiancia(Vec3::ZERO, Vec3::Z, 40000);
    assert!((meia / aberta - 0.5).abs() < 0.01, "{}", meia / aberta);
}

/// Incidência normal em vidro 1,5: ((1,5−1)/(1,5+1))² = 0,04. Rasante reflete quase tudo; de dentro,
/// além do ângulo crítico (sen θ > 1/1,5, θ > 41,8°), reflete tudo. No ângulo de Brewster
/// (atan 1,5) a polarização p zera e sobra metade de r_s² = ((1−2,25)/(1+2,25))² / 2 = 0,0740.
#[test]
fn fresnel_nos_pontos_conhecidos() {
    assert!((fresnel(1., 1.5) - 0.04).abs() < 1e-4);
    assert!(fresnel(0.001, 1.5) > 0.99);
    assert_eq!(fresnel((45f32).to_radians().cos(), 1. / 1.5), 1.);
    assert!(fresnel((40f32).to_radians().cos(), 1. / 1.5) < 1.);
    let b = fresnel((1.5f32).atan().cos(), 1.5);
    assert!((b - 0.0740).abs() < 1e-3, "{b}");
}

fn cena_cheia() -> Preparada {
    let mut c = cena(Material { cor: Vec3::new(0.8, 0.3, 0.1), metal: 0.5, rugosidade: 0.3, verniz: 0.5, ..Default::default() });
    c.luzes.push(Luz::Area { centro: Vec3::new(-20., -30., 30.), u: Vec3::X * 8., v: Vec3::new(0., 0.7, 0.7) * 8., radiancia: Vec3::splat(3.) });
    c.ambiente = Arc::new(Ambiente::imagem(8, 4, (0..32).map(|i| Vec3::splat(i as f32 / 32.)).collect(), 0.3));
    c.piso = Piso::Sombra { z: -10. };
    c.fundo = Fundo::Degrade([0.9; 3], [0.5; 3]);
    c.camera.lente = 1.;
    Preparada::nova(c)
}

#[test]
fn mesma_semente_mesma_imagem_com_qualquer_numero_de_fios() {
    let p = cena_cheia();
    let (aj, rev) = (Ajustes::default(), Revelacao::default());
    let a = imagem(&p, &aj, &rev, 80, 60, 6, 1);
    let b = imagem(&p, &aj, &rev, 80, 60, 6, 7);
    assert!(a == b);
    assert!(a != imagem(&p, &Ajustes { semente: 2, ..aj }, &rev, 80, 60, 6, 4));
}

#[test]
fn ladrilhos_iguais_a_imagem_inteira() {
    let p = cena_cheia();
    let aj = Ajustes::default();
    for reducao_ruido in [false, true] {
        let rev = Revelacao { reducao_ruido, ..Default::default() };
        let tudo = imagem(&p, &aj, &rev, 110, 90, 4, 4);
        for r in [[0u32, 0, 50, 40], [50, 40, 60, 50], [40, 0, 30, 90]] {
            let q = ladrilho(&p, &aj, &rev, 110, 90, r, 4, 4, &|| false);
            for y in 0..r[3] {
                let o = (((r[1] + y) * 110 + r[0]) * 4) as usize;
                let d = (y * r[2] * 4) as usize;
                assert_eq!(&tudo.rgba[o..o + r[2] as usize * 4], &q.rgba[d..d + r[2] as usize * 4], "ruído {reducao_ruido} linha {y} de {r:?}");
            }
        }
    }
}

/// 4 s a 24 qps são 96 quadros. Volta completa: o primeiro fica na pose base e o último um passo
/// (3,75°) antes dela. Voo: primeiro e último são as próprias câmeras.
#[test]
fn quadros_do_filme() {
    assert_eq!(filme::quadros(4., 24), 96);
    let base = Pose { alvo: Vec3::ZERO, giro: 0.5, inclinacao: 0.3, distancia: 100. };
    let de = |i| filme::giro(base, 360., filme::instante(i, 96, true, false));
    assert_eq!(de(0), base);
    assert!((de(95).giro - (0.5 + (360f32 - 3.75).to_radians())).abs() < 1e-5);
    let outra = Pose { alvo: Vec3::X, giro: 2.5, inclinacao: 0.8, distancia: 50. };
    let v = |i| filme::voo(&[base, outra], filme::instante(i, 96, false, true)).unwrap();
    assert_eq!(v(0), base);
    assert!((v(95).olho() - outra.olho()).length() < 1e-3);
    assert_eq!((filme::explosao(0.), filme::explosao(0.5)), (0., 1.));
}

#[test]
fn gravacao_retoma_do_ultimo_quadro_e_o_gif_abre() {
    let pasta = std::env::temp_dir().join(format!("fenkra_filme_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&pasta);
    let q = |v: u8| fenkra_render::imagem::Imagem { l: 40, a: 30, rgba: (0..1200).flat_map(|i| [v, (i % 251) as u8, 30, 255]).collect() };
    let s = Sequencia::abrir(&pasta, 3, "a").unwrap();
    s.gravar_quadro(0, &q(10)).unwrap();
    s.gravar_quadro(1, &q(90)).unwrap();
    assert_eq!(Sequencia::abrir(&pasta, 3, "a").unwrap().proximo(), 2);
    s.gravar_quadro(2, &q(200)).unwrap();
    let gif = pasta.join("g.gif");
    s.gif(&gif, 10, 800).unwrap();
    let b = std::fs::read(&gif).unwrap();
    assert!(b.starts_with(b"GIF89a") && b.ends_with(&[0, 0x3b]) && b.len() > 1000);
    // filme diferente na mesma pasta começa do zero
    assert_eq!(Sequencia::abrir(&pasta, 3, "b").unwrap().proximo(), 0);
    let _ = std::fs::remove_dir_all(&pasta);
}

/// Casca de vidro: esfera de fora com raio 10 e a de dentro com raio 9 e normal para a cavidade.
fn casca() -> Vec<Objeto> {
    let fora = esfera(10.);
    let d = esfera(9.);
    let dentro = Malha::nova(d.pos.clone(), d.nrm.iter().map(|n| -*n).collect(), d.tris.clone());
    vec![Objeto { malha: fora, posicao: Affine3A::IDENTITY, material: 0, chave: 1 }, Objeto { malha: dentro, posicao: Affine3A::IDENTITY, material: 0, chave: 1 }]
}

fn vidro(cor: Vec3) -> Material {
    Material { cor, transparencia: 1., rugosidade: 0., ..Default::default() }
}

/// Forno branco com peça dentro do vidro: tudo devolve 1, então a esfera branca de dentro também. O que
/// a casca reflete volta para a esfera (casca concêntrica: o raio refletido repete a mesma distância ao
/// centro). Com só duas rebatidas, como no filme rápido, antes o interior saía preto; agora falta só a
/// luz da terceira volta, (0,18)³ < 1%. Folga para a conta em linha reta da casca.
#[test]
fn interior_do_vidro_aparece() {
    let mut c = cena(vidro(Vec3::ONE));
    c.objetos = casca();
    c.materiais.push(Material { cor: Vec3::ONE, especular: 0., ..Default::default() });
    c.objetos.push(Objeto { malha: esfera(5.), posicao: Affine3A::IDENTITY, material: 1, chave: 2 });
    c.ambiente = Arc::new(Ambiente::Liso(Vec3::ONE));
    c.camera = Camera::olhando(Vec3::new(0., -100., 0.), Vec3::ZERO, Vec3::Z, 0.02);
    let p = Preparada::nova(c);
    for aj in [Ajustes { rebatidas: 2, rapido: true, ..Default::default() }, Ajustes { rebatidas: 12, ..Default::default() }] {
        let mut ac = Acumulador::novo(9, 9);
        ac.somar(&p, &aj, 800, 2, &|| false);
        let v = ac.media(4, 4);
        assert!((v - Vec3::ONE).abs().max_element() < 0.07, "{aj:?}: {v}");
    }
}

/// Lâmpada 20 mm acima do ponto (fora do eixo, para não cair no polo da malha), através de uma casca de
/// vidro, tudo na vertical: 400/20² = 1 sem vidro. Cada superfície reflete 4% e tinge com cor^(1/4); são duas: 0,96² × 0,0625^(1/2) = 0,2304.
/// Um corpo opaco no caminho corta tudo.
#[test]
fn luz_atravessa_o_vidro_com_a_cor_dele() {
    let mut c = Cena { objetos: casca(), materiais: vec![vidro(Vec3::splat(0.0625))], ..Default::default() };
    c.luzes.push(Luz::Ponto { pos: Vec3::new(0.7, 0.4, 20.), intensidade: Vec3::splat(400.), raio: 0. });
    let p = Vec3::new(0.7, 0.4, 0.);
    let e = Preparada::nova(c.clone()).irradiancia(p, Vec3::Z, 4);
    assert!((e - 0.2304).abs() < 0.003, "{e}");
    c.materiais[0].transparencia = 0.;
    assert_eq!(Preparada::nova(c).irradiancia(p, Vec3::Z, 4), 0.);
}

/// Com fundo em degradê, o vidro mostra o fundo da imagem: no centro da esfera maciça e neutra passam
/// 0,96² = 92% dele, e não a luz de ambiente, que aqui é preta. Fundo 200/255: perto de 184.
#[test]
fn vidro_mostra_o_fundo_da_imagem() {
    let mut c = cena(vidro(Vec3::ONE));
    let f = 200. / 255.;
    c.fundo = Fundo::Degrade([f; 3], [f; 3]);
    c.camera = Camera::olhando(Vec3::new(0., -100., 0.), Vec3::ZERO, Vec3::Z, 0.02);
    let rev = Revelacao { reducao_ruido: false, ..Default::default() };
    let i = imagem(&Preparada::nova(c), &Ajustes::default(), &rev, 9, 9, 800, 2);
    let v = i.rgba[(4 * 9 + 4) * 4] as i32;
    assert!((v - 184).abs() <= 5, "{v}");
}
