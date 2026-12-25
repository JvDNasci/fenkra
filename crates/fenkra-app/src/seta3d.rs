// SPDX-License-Identifier: LGPL-2.1-or-later
//! Seta de manipulação com volume (B598), o mesmo desenho em todas as bancadas: haste com luz e
//! sombra, ponta cônica iluminada pela luz escolhida e, nos arcos, o anel graduado. O tamanho é em
//! pixels da tela: não muda com o zoom.

use eframe::egui::{self, Color32, Pos2, Shape, Stroke, Vec2};

pub const COMPRIMENTO: f32 = 14.;
pub const MEIA: f32 = 7.;
/// Quanto a ponta cresce sob o cursor ou arrastando.
pub const CRESCE: f32 = 1.2;

fn mistura(a: Color32, b: Color32, k: f32) -> Color32 {
    a.lerp_to_gamma(b, k)
}

fn elipse(centro: Pos2, n: Vec2, d: Vec2, meia: f32, fundo: f32, cor: Color32) -> Shape {
    let pts = (0..14).map(|i| {
        let a = std::f32::consts::TAU * i as f32 / 14.;
        centro + n * (a.cos() * meia) + d * (a.sin() * fundo)
    });
    Shape::convex_polygon(pts.collect(), cor, Stroke::NONE)
}

/// Ponta cônica com a base em `base`, apontando em `dir`. A primeira forma é a silhueta inteira.
pub fn cone(base: Pos2, dir: Vec2, cor: Color32, escala: f32) -> Vec<Shape> {
    let d = if dir.length() > 1e-3 { dir.normalized() } else { Vec2::X };
    let n = egui::vec2(-d.y, d.x);
    let (c, m) = (COMPRIMENTO * escala, MEIA * escala);
    let apice = base + d * c;
    // o lado virado para a luz escolhida é o claro
    let claro = if n.dot(crate::acabamento_ui::luz_na_tela()) >= 0. { n } else { -n };
    let sombra = mistura(cor, Color32::BLACK, 0.34);
    let brilho = mistura(cor, Color32::WHITE, 0.30);
    vec![
        Shape::convex_polygon(vec![apice, base + n * m, base - n * m], cor, Stroke::new(1., Color32::from_black_alpha(130))),
        Shape::convex_polygon(vec![apice, base, base - claro * m], sombra, Stroke::NONE),
        Shape::convex_polygon(vec![apice, base + claro * (m * 0.62), base + claro * (m * 0.14)], brilho, Stroke::NONE),
        elipse(base, n, d, m, m * 0.36, sombra),
    ]
}

/// Haste com volume: sombra por baixo, corpo e um fio de luz.
pub fn haste(a: Pos2, b: Pos2, cor: Color32, esp: f32) -> Vec<Shape> {
    let d = if (b - a).length() > 1e-3 { (b - a).normalized() } else { Vec2::X };
    let n = egui::vec2(-d.y, d.x);
    let claro = if n.dot(crate::acabamento_ui::luz_na_tela()) >= 0. { n } else { -n };
    let desl = claro * (esp * 0.22);
    vec![
        Shape::line_segment([a, b], Stroke::new(esp + 2., Color32::from_black_alpha(80))),
        Shape::line_segment([a, b], Stroke::new(esp + 0.5, cor)),
        Shape::line_segment([a + desl, b + desl], Stroke::new(esp * 0.35, mistura(cor, Color32::WHITE, 0.45))),
    ]
}

/// Seta inteira de `a` até a base da ponta em `b`; `quente` é sob o cursor ou arrastando.
pub fn seta(p: &egui::Painter, a: Pos2, b: Pos2, cor: Color32, quente: bool) {
    let d = if (b - a).length() > 1. { (b - a).normalized() } else { Vec2::X };
    let e = if quente { CRESCE } else { 1. };
    if quente {
        p.circle_filled(b + d * (COMPRIMENTO * 0.4), COMPRIMENTO, cor.gamma_multiply(0.18));
    }
    p.extend(haste(a, b, cor, if quente { 3.5 } else { 2.5 }));
    p.extend(cone(b, d, cor, e));
}

/// Ângulos (graus) dos riscos do anel e se cada um é maior (múltiplo de 45).
pub fn riscos() -> impl Iterator<Item = (f64, bool)> {
    (0..24).map(|k| (k as f64 * 15., k % 3 == 0))
}

/// Anel graduado: um risco a cada 15 graus, mais longo nos múltiplos de 45. `no_anel` dá o ponto da
/// tela de um ângulo do arco.
pub fn graduacao(no_anel: impl Fn(f64) -> Option<Pos2>, centro: Pos2, cor: Color32) -> Vec<Shape> {
    riscos()
        .filter_map(|(a, maior)| {
            let p = no_anel(a)?;
            let para_dentro = (centro - p).normalized();
            let (px, esp, alfa) = if maior { (7., 1.5, 0.9) } else { (4., 1., 0.55) };
            Some(Shape::line_segment([p, p + para_dentro * px], Stroke::new(esp, cor.gamma_multiply(alfa))))
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_ponta_aponta_no_sentido_e_tem_dois_lados() {
        let s = cone(Pos2::ZERO, egui::vec2(0., -1.), Color32::LIGHT_BLUE, 1.);
        let Shape::Path(t) = &s[0] else { panic!() };
        assert!(t.points.iter().any(|p| p.y <= -COMPRIMENTO + 0.01));
        let (Shape::Path(sombra), Shape::Path(luz)) = (&s[1], &s[2]) else { panic!() };
        assert_ne!(sombra.fill, luz.fill, "volume: um lado claro e outro escuro");
    }

    #[test]
    fn o_anel_tem_24_riscos_e_8_maiores() {
        assert_eq!(riscos().count(), 24);
        assert_eq!(riscos().filter(|r| r.1).count(), 8);
        let g = graduacao(|a| Some(Pos2::new(a.to_radians().cos() as f32 * 50., a.to_radians().sin() as f32 * 50.)), Pos2::ZERO, Color32::WHITE);
        assert_eq!(g.len(), 24);
    }
}
