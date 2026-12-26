// SPDX-License-Identifier: LGPL-2.1-or-later
//! B605: clarão suave no fundo do 3D que acompanha o mouse, atrás da peça.
//!
//! O clarão entra no estilo da vista, que é a chave do redesenho: mouse parado dá o mesmo estilo e a
//! vista não se redesenha; aqui nada pede quadro novo. Some no alto contraste, no modo leve, com
//! "reduzir movimento", com imagem de fundo e em cena pesada, em que cada redesenho custa caro.

use crate::estilo::{alto_contraste, mistura, Rgb};
use crate::settings::Settings;
use crate::theme::ThemeDef;
use eframe::egui::{Pos2, Rect};
use fenkra_core::linhas_cfg::PredefinidoLinhas;

/// Mistura máxima no centro: mais que isto o clarão disputaria com a peça.
const FORCA_ESCURO: f32 = 0.12;
const FORCA_CLARO: f32 = 0.08;
/// Passo do mouse que conta como movimento, em pontos da tela.
const PASSO: f32 = 2.;
/// Acima disto (índices da malha) o clarão se desliga sozinho.
const PESADA: u32 = 3_000_000;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Foco {
    /// posição na vista, de 0 a 1, a partir do canto de cima à esquerda
    pub ponto: [f32; 2],
    pub cor: Rgb,
    /// mistura no centro
    pub forca: f32,
}

impl Foco {
    /// Os dois vetores do shader: ponto em pixels e força; cor.
    pub fn uniforme(foco: Option<Foco>, tamanho: [u32; 2]) -> [[f32; 4]; 2] {
        let Some(f) = foco else { return [[0.; 4]; 2] };
        let c = f.cor.map(|x| f32::from(x) / 255.);
        [[f.ponto[0] * tamanho[0] as f32, f.ponto[1] * tamanho[1] as f32, f.forca, 0.], [c[0], c[1], c[2], 1.]]
    }
}

/// Cor e força do clarão sobre o fundo: clareia o escuro; no claro, um toque da cor de destaque.
fn tinta(def: &ThemeDef, fundo: Rgb) -> (Rgb, f32) {
    let claro = fundo.iter().map(|c| u32::from(*c)).sum::<u32>() > 382;
    if claro { (def.accent, FORCA_CLARO) } else { (mistura(fundo, [255; 3], 0.9), FORCA_ESCURO) }
}

/// Clarão deste quadro; `None` quando está desligado ou não cabe.
pub fn foco(s: &Settings, def: &ThemeDef, vista: Rect, mouse: Option<Pos2>, indices: u32, imagem: bool) -> Option<Foco> {
    let forca = s.acabamento.fundo_mouse.clamp(0., 1.);
    let desligado = forca <= 0. || s.modo_leve || s.acessibilidade.reduzir_movimento || imagem || indices > PESADA;
    if desligado || alto_contraste(def) || PredefinidoLinhas::de(&s.linhas) == Some(PredefinidoLinhas::AltoContraste) {
        return None;
    }
    let m = mouse.filter(|p| vista.contains(*p))? - vista.min;
    let passo = |v: f32, lado: f32| (v / PASSO).round() * PASSO / lado.max(1.);
    let estilo = s.style();
    let fundo = if estilo.gradient { mistura(estilo.bg_bottom, estilo.bg_top, 0.5) } else { estilo.bg_bottom };
    let (cor, maxima) = tinta(def, fundo);
    Some(Foco { ponto: [passo(m.x, vista.width()), passo(m.y, vista.height())], cor, forca: forca * maxima })
}

/// Captura sem mouse: `FENKRA_DEMO_FUNDO_MOUSE=0.7,0.3` põe o mouse nessa fração da vista.
pub fn mouse_de_demonstracao(vista: Rect) -> Option<Pos2> {
    static FRACAO: std::sync::OnceLock<Option<(f32, f32)>> = std::sync::OnceLock::new();
    let (x, y) = (*FRACAO.get_or_init(|| {
        let v = std::env::var("FENKRA_DEMO_FUNDO_MOUSE").ok()?;
        let (x, y) = v.split_once(',')?;
        Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
    }))?;
    Some(Pos2::new(vista.left() + vista.width() * x, vista.top() + vista.height() * y))
}

/// A peça, na cor do tema, quase some no fundo escolhido?
pub fn fundo_esconde_a_peca(def: &ThemeDef, fundo: Rgb) -> bool {
    crate::estilo::contraste(def.peca.unwrap_or(crate::theme::PECA_PADRAO), fundo) < 1.25
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::estilo::contraste;
    use eframe::egui::{pos2, vec2};

    fn vista() -> Rect {
        Rect::from_min_size(pos2(100., 50.), vec2(800., 400.))
    }

    fn comum() -> ThemeDef {
        crate::theme::builtin().into_iter().find(|t| !alto_contraste(t)).unwrap()
    }

    #[test]
    fn segue_o_mouse_e_parado_nao_muda_o_estilo() {
        let (s, def) = (Settings::default(), comum());
        let f = |p| foco(&s, &def, vista(), Some(p), 0, false);
        // (500, 250) é o centro da vista
        assert_eq!(f(pos2(500., 250.)).unwrap().ponto, [0.5, 0.5]);
        // a vista só se redesenha quando o estilo muda: parado (ou tremendo menos que um ponto), é o mesmo
        let estilo = |p| crate::render::ViewStyle { foco: f(p), ..s.style() };
        assert!(estilo(pos2(500., 250.)) == estilo(pos2(500.4, 249.7)));
        assert!(estilo(pos2(500., 250.)) != estilo(pos2(510., 250.)));
        assert_eq!(f(pos2(20., 20.)), None, "mouse fora da vista");
        assert_eq!(foco(&s, &def, vista(), None, 0, false), None);
    }

    #[test]
    fn desliga_na_opcao_no_alto_contraste_no_modo_leve_e_com_menos_movimento() {
        let def = comum();
        let liga = |s: &Settings, def: &ThemeDef| foco(s, def, vista(), Some(pos2(300., 200.)), 0, false).is_some();
        let s = Settings::default();
        assert!(liga(&s, &def));
        let mut t = s.clone();
        t.acabamento.fundo_mouse = 0.;
        assert!(!liga(&t, &def));
        let mut t = s.clone();
        t.modo_leve = true;
        assert!(!liga(&t, &def));
        let mut t = s.clone();
        t.acessibilidade.reduzir_movimento = true;
        assert!(!liga(&t, &def));
        let mut t = s.clone();
        t.linhas = PredefinidoLinhas::AltoContraste.estilo();
        assert!(!liga(&t, &def));
        // branco puro sobre preto puro: contraste 21, tema de alto contraste
        let mut alto = def.clone();
        (alto.text, alto.panel) = ([255; 3], [0; 3]);
        assert!(alto_contraste(&alto) && !liga(&s, &alto));
        assert!(foco(&s, &def, vista(), Some(pos2(300., 200.)), PESADA + 1, false).is_none());
        assert!(foco(&s, &def, vista(), Some(pos2(300., 200.)), 0, true).is_none());
    }

    #[test]
    fn clarao_fica_discreto_em_todos_os_temas() {
        for def in crate::theme::builtin() {
            for fundo in [def.bg_top, def.bg_bottom] {
                let (cor, forca) = tinta(&def, fundo);
                let centro = mistura(fundo, cor, forca);
                assert!(contraste(centro, fundo) < 1.6, "{}: {}", def.name, contraste(centro, fundo));
            }
        }
    }

    #[test]
    fn aviso_so_quando_a_peca_some_no_fundo() {
        let mut def = comum();
        def.peca = Some([120, 130, 140]);
        assert!(fundo_esconde_a_peca(&def, [122, 131, 140]));
        assert!(!fundo_esconde_a_peca(&def, [20, 22, 26]) && !fundo_esconde_a_peca(&def, [250; 3]));
    }
}
