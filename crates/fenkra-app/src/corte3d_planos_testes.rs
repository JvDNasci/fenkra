// SPDX-License-Identifier: LGPL-2.1-or-later
use super::*;
use crate::corte3d::{area, barreira, contem, escondido, preencher, publicar, segmentos, Mascara};
use fenkra_core::Id;

/// Caixa fechada de 80 × 40 × 20 na origem.
fn caixa() -> (Vec<f32>, Vec<u32>) {
    let p: Vec<f32> = (0..8).flat_map(|c| [if c & 1 == 0 { 0. } else { 80. }, if c & 2 == 0 { 0. } else { 40. }, if c & 4 == 0 { 0. } else { 20. }]).collect();
    let q = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    (p, q.iter().flat_map(|f| [f[0], f[1], f[2], f[0], f[2], f[3]]).collect())
}

const LIM: (Vec3, Vec3) = (Vec3::ZERO, Vec3::new(80., 40., 20.));

#[test]
fn aparar_fecha_o_contorno() {
    let (p, i) = caixa();
    let s = segmentos(&p, &i, Vec3::Z, 7.);
    let (u, v) = base(Vec3::Z);
    // x <= 30 na seção de 80 x 40: 30 x 40 = 1200
    let r = aparar(&s, Vec2::new(Vec3::X.dot(u), Vec3::X.dot(v)), 30.);
    assert!((area(&preencher(&r)) - 1200.).abs() < 0.05, "{}", area(&preencher(&r)));
    let uv = |x: f32, y: f32| Vec2::new(Vec3::new(x, y, 0.).dot(u), Vec3::new(x, y, 0.).dot(v));
    assert!(contem(&r, uv(10., 10.)) && !contem(&r, uv(50., 10.)));
    // semiespaço paralelo: tudo ou nada
    assert_eq!(aparar(&s, Vec2::ZERO, 1.).len(), s.len());
    assert!(aparar(&s, Vec2::ZERO, -1.).is_empty());
}

#[test]
fn tampas_somadas_e_do_quarto() {
    let (p, i) = caixa();
    let corpo = [Corpo { id: Id(1), cor: [120, 140, 160], posicoes: &p, indices: &i }];
    // some x > 30 e some y > 25
    let planos = [[1., 0., 0., 30.], [0., 1., 0., 25.]];
    let areas = |quarto| -> Vec<(usize, f32)> { tampar(&corpo, &planos, quarto, 90., [20; 3], [250; 3]).0.iter().map(|s| (s.plano, s.area)).collect() };
    // somados resta 30 x 25 x 20: tampas de 25 x 20 = 500 e 30 x 20 = 600
    let v = areas(false);
    assert_eq!(v.len(), 2);
    assert!(v[0].0 == 0 && (v[0].1 - 500.).abs() < 1. && v[1].0 == 1 && (v[1].1 - 600.).abs() < 1., "{v:?}");
    // no quarto some só x > 30 e y > 25: tampas de (40 - 25) x 20 = 300 e (80 - 30) x 20 = 1000
    let v = areas(true);
    assert!((v[0].1 - 300.).abs() < 1. && (v[1].1 - 1000.).abs() < 1., "{v:?}");
}

#[test]
fn selecao_respeita_os_dois_modos() {
    let (p, i) = caixa();
    let corpo = [Corpo { id: Id(1), cor: [120, 140, 160], posicoes: &p, indices: &i }];
    let planos = vec![[1., 0., 0., 30.], [0., 1., 0., 25.]];
    let por = |quarto: bool| {
        let s = tampar(&corpo, &planos, quarto, 90., [20; 3], [250; 3]).0;
        publicar(Some(Mascara { planos: planos.clone(), quarto, livres: vec![], tampas: s.into_iter().map(|s| (s.plano, s.segs)).collect() }));
    };
    let (so_x, canto, dentro) = (Vec3::new(50., 10., 10.), Vec3::new(50., 30., 10.), Vec3::new(10., 10., 10.));
    por(false);
    assert!(escondido(0, so_x) && escondido(0, canto) && !escondido(0, dentro));
    // olhando de +X para -X em y = 10: a tampa de x = 30 está a 100 - 30 = 70
    let t = barreira(Vec3::new(100., 10., 10.), -Vec3::X);
    assert!((t - 70.).abs() < 0.2, "{t}");
    por(true);
    assert!(!escondido(0, so_x) && escondido(0, canto));
    // em y = 10 a peça está inteira: não há tampa; em y = 30, há
    assert_eq!(barreira(Vec3::new(100., 10., 10.), -Vec3::X), f32::MAX);
    assert!((barreira(Vec3::new(100., 30., 10.), -Vec3::X) - 70.).abs() < 0.2);
    publicar(None);
}

#[test]
fn mais_tirar_e_quarto() {
    let mut c = Corte3d { ligado: true, ..Default::default() };
    assert_eq!(c.equacoes(Some(LIM)), vec![[0., 0., 1., 10.]]);
    c.quarto = true;
    assert!(!c.so_o_canto(), "com um plano só não há quarto");
    c.mais_um();
    c.mais_um();
    c.mais_um();
    // Z já existe: entram X e Y, e o quarto pedido não passa de três
    assert_eq!(c.lista().iter().map(|p| p.normal).collect::<Vec<_>>(), [Vec3::Z, Vec3::X, Vec3::Y]);
    assert_eq!(c.ativo, 2);
    c.tirar(0);
    assert_eq!((c.normal, c.extras.len(), c.ativo), (Vec3::X, 1, 1));
    c.tirar(1);
    c.tirar(0);
    assert_eq!(c.lista().len(), 1, "o último plano não sai");
    // olho em (+x, -y): some x > 40 e y < 20
    c.quarto_de_corte(LIM, Vec3::new(500., -500., 300.));
    let e = c.equacoes(Some(LIM));
    assert!(some(&e, c.so_o_canto(), Vec3::new(60., 5., 5.)));
    assert!(!some(&e, true, Vec3::new(60., 35., 5.)) && !some(&e, true, Vec3::new(20., 5., 5.)));
}

#[test]
fn os_planos_vao_e_voltam_no_arquivo() {
    let mut c = Corte3d { ligado: true, normal: Vec3::X, pos: Some(30.), ..Default::default() };
    // um plano só grava como antes
    let um = serde_json::to_string(&c.salvo(Some(LIM)).unwrap()).unwrap();
    assert!(!um.contains("mais") && !um.contains("quarto"));
    c.mais_um();
    c.trocar(1, Plano { normal: Vec3::Y, pos: Some(12.), inverte: true });
    c.quarto = true;
    let v: fenkra_core::CorteSalvo = serde_json::from_str(&serde_json::to_string(&c.salvo(Some(LIM)).unwrap()).unwrap()).unwrap();
    let mut d = Corte3d::default();
    d.restaurar(Some(&v));
    assert_eq!(d.equacoes(Some(LIM)), c.equacoes(Some(LIM)));
    assert!(d.so_o_canto());
    // vista antiga, com um plano, não herda os extras
    let antiga: fenkra_core::CorteSalvo = serde_json::from_str(r#"{"normal":[0,0,1],"pos":5}"#).unwrap();
    d.restaurar(Some(&antiga));
    assert!(d.extras.is_empty() && !d.quarto);
}

#[test]
fn textos_com_traducao() {
    for t in crate::corte3d_ui::TEXTOS_PLANOS {
        assert!(crate::i18n::tem_traducao(t), "{t}");
    }
}
