// SPDX-License-Identifier: LGPL-2.1-or-later
//! B609: decide quando o acabamento do 3D vale e onde fica a sombra de contato.

use crate::render::{DisplayMode, ViewStyle};
use glam::Vec3;

/// Ligado nos sombreados com iluminação realista, fora do modo leve e do nível Rápido.
/// `FENKRA_DEMO_ACABAMENTO=0` desliga, para comparar capturas e medir o quadro.
pub fn ligado(s: &ViewStyle) -> bool {
    static FORCADO: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let desligado = *FORCADO.get_or_init(|| std::env::var("FENKRA_DEMO_ACABAMENTO").is_ok_and(|v| v == "0"));
    !desligado
        && s.realista
        && !s.leve
        && s.efeitos.nivel != crate::render_efeitos::Nivel::Rapido
        && matches!(s.mode, DisplayMode::SombreadoArestas | DisplayMode::Sombreado)
}

/// Os dois uniformes da sombra de contato: (centro x, y, meia largura, meia altura) e (z, borda).
/// `None` sem peça ou com o olho abaixo da base.
pub fn contato(caixa: Option<(Vec3, Vec3)>, olho_z: f32) -> Option<([f32; 4], [f32; 4])> {
    let (lo, hi) = caixa?;
    let t = hi - lo;
    let diagonal = t.length();
    if !diagonal.is_finite() || diagonal <= 0. || olho_z <= lo.z {
        return None;
    }
    let c = (lo + hi) * 0.5;
    // a borda cresce com a peça, e a base fica um fio abaixo para não brigar com a face de baixo
    let borda = (t.x.min(t.y) * 0.25).max(diagonal * 0.04);
    Some(([c.x, c.y, t.x * 0.5, t.y * 0.5], [lo.z - diagonal * 1e-3, borda, 0., 0.]))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn contato_sob_a_caixa_e_some_por_baixo() {
        // caixa 40 x 20 x 10 com base em z = 5: centro (10, 0), meias 20 e 10; borda = 20 * 0,25 = 5
        let caixa = Some((Vec3::new(-10., -10., 5.), Vec3::new(30., 10., 15.)));
        let (a, b) = contato(caixa, 100.).unwrap();
        assert_eq!(a, [10., 0., 20., 10.]);
        assert!((b[1] - 5.).abs() < 1e-6 && b[0] < 5.);
        assert!(contato(caixa, 0.).is_none());
        assert!(contato(None, 100.).is_none());
    }
}
