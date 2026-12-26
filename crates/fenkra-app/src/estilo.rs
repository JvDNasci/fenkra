// SPDX-License-Identifier: LGPL-2.1-or-later
//! Papéis de cor do 3D (B608): seleção, mouse em cima, referência, etiqueta e luz, calculados do
//! tema, do fundo real da vista e da cor da peça. Nenhuma tela escolhe cor: escolhe o papel.
//!
//! As contas são puras sobre [`ThemeDef`]; o que muda por quadro (fundo, peça, intensidade) entra
//! por [`definir_cena`], para quem desenha no 3D sem ter o `App` na mão.

use crate::theme::ThemeDef;
use eframe::egui::Color32;
use std::sync::RwLock;

pub type Rgb = [u8; 3];

const BRANCO: Rgb = [255, 255, 255];
const PRETO: Rgb = [0, 0, 0];
/// Faixa de matiz (graus) do laranja ao amarelo: ali o destaque do tema não serve de seleção.
const QUENTE: (f32, f32) = (20., 65.);
/// Contraste mínimo de um traço de seleção contra o fundo e a peça.
pub const CONTRASTE_TRACO: f32 = 3.;

/// Contraste relativo (1 a 21) entre duas cores de tela.
pub fn contraste(a: Rgb, b: Rgb) -> f32 {
    let lum = |c: Rgb| {
        let f = |v: u8| {
            let v = v as f32 / 255.;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

pub fn mistura(a: Rgb, b: Rgb, k: f32) -> Rgb {
    [0, 1, 2].map(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * k).round() as u8)
}

/// Matiz (graus), saturação e valor.
pub fn hsv(c: Rgb) -> (f32, f32, f32) {
    let [r, g, b] = c.map(|x| x as f32 / 255.);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d <= 0. {
        0.
    } else if max == r {
        60. * ((g - b) / d).rem_euclid(6.)
    } else if max == g {
        60. * ((b - r) / d + 2.)
    } else {
        60. * ((r - g) / d + 4.)
    };
    (h, if max > 0. { d / max } else { 0. }, max)
}

pub(crate) fn de_hsv(h: f32, s: f32, v: f32) -> Rgb {
    let h = h.rem_euclid(360.) / 60.;
    let c = v * s;
    let x = c * (1. - (h % 2. - 1.).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.),
        1 => (x, c, 0.),
        2 => (0., c, x),
        3 => (0., x, c),
        4 => (x, 0., c),
        _ => (c, 0., x),
    };
    [r, g, b].map(|k| ((k + v - c) * 255.).round() as u8)
}

/// Laranja ou amarelo de verdade (cinza quente não conta).
pub fn e_quente(c: Rgb) -> bool {
    let (h, s, v) = hsv(c);
    s > 0.25 && v > 0.25 && h >= QUENTE.0 && h <= QUENTE.1
}

/// O destaque do tema, ou um tom frio com o mesmo peso quando ele é quente (o vermelho alaranjado
/// também: no véu volta a parecer laranja).
pub(crate) fn tom_base(def: &ThemeDef) -> Rgb {
    let (h, s, v) = hsv(def.accent);
    if s > 0.25 && h > 8. && h <= QUENTE.1 + 1. {
        de_hsv(200., s, v)
    } else {
        def.accent
    }
}

/// Traço sobre o 3D: a cor e o contorno de apoio.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Traco {
    pub cor: Rgb,
    /// contorno do lado oposto em luminosidade, desenhado por baixo
    pub halo: Rgb,
    /// a cor sozinha não alcança o contraste: o contorno duplo é obrigatório, até no mouse em cima
    pub duplo: bool,
}

/// Ajusta a luminosidade (mistura com branco ou preto) até ler sobre todas as superfícies.
pub(crate) fn ajustado(base: Rgb, sobre: &[Rgb]) -> Traco {
    let pior = |c: Rgb| sobre.iter().map(|s| contraste(c, *s)).fold(f32::MAX, f32::min);
    let mut melhor = (pior(base), base);
    'busca: for passo in 0..=20 {
        let k = passo as f32 / 20.;
        for alvo in [PRETO, BRANCO] {
            let c = mistura(base, alvo, k);
            let p = pior(c);
            if p >= CONTRASTE_TRACO {
                melhor = (p, c);
                break 'busca;
            }
            // sem solução, fica a de melhor pior caso sem perder o matiz
            if k <= 0.6 && p > melhor.0 {
                melhor = (p, c);
            }
        }
    }
    if melhor.0 < CONTRASTE_TRACO {
        if let Some(t) = par_duplo(base, sobre) {
            return t;
        }
    }
    let cor = melhor.1;
    let halo = if contraste(cor, BRANCO) >= contraste(cor, PRETO) { BRANCO } else { PRETO };
    Traco { cor, halo, duplo: melhor.0 < CONTRASTE_TRACO }
}

/// Sem cor única (fundo e peça de lados opostos): o tom mais perto do de base em que, sobre cada
/// superfície, a cor ou o contorno dela alcançam o contraste.
fn par_duplo(base: Rgb, sobre: &[Rgb]) -> Option<Traco> {
    (0..=20).flat_map(|p| [PRETO, BRANCO].map(|alvo| mistura(base, alvo, p as f32 / 20.))).find_map(|cor| {
        [BRANCO, PRETO].into_iter().find(|halo| contraste(cor, *halo) >= CONTRASTE_TRACO && sobre.iter().all(|s| contraste(cor, *s).max(contraste(*halo, *s)) >= CONTRASTE_TRACO)).map(|halo| Traco { cor, halo, duplo: true })
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Estado {
    Mouse,
    Selecionado,
    Referencia,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Entidade {
    Face,
    Aresta,
    Plano,
}

/// O que a pintura precisa saber além do tema.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cena {
    pub fundo_alto: Rgb,
    pub fundo_baixo: Rgb,
    pub peca: Rgb,
    /// 1 = padrão; ajuste da pessoa na força do véu e do traço
    pub intensidade: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Paleta {
    pub selecao: Traco,
    pub mouse: Traco,
    pub referencia: Traco,
    /// volume que o comando aberto vai criar: cor e opacidade próprias, longe da seleção e da peça
    pub previa: Rgb,
    pub alfa_previa: f32,
    pub escuro: bool,
    pub alto_contraste: bool,
    pub intensidade: f32,
}

pub fn alto_contraste(def: &ThemeDef) -> bool {
    def.name.to_lowercase().contains("contrast") || contraste(def.text, def.panel) >= 17.
}

pub fn paleta(def: &ThemeDef, cena: &Cena) -> Paleta {
    let sobre = [cena.fundo_alto, cena.fundo_baixo, cena.peca];
    let base = tom_base(def);
    let selecao = ajustado(base, &sobre);
    // o mouse em cima é o mesmo tom com menos força
    let (h, s, v) = hsv(base);
    let mouse = ajustado(de_hsv(h, s * 0.65, (v + 0.15).min(1.)), &sobre);
    // referência: tom vizinho, sem cair na faixa quente
    let vizinho = [h - 40., h + 40.].into_iter().map(|k| de_hsv(k, s.max(0.45), v)).find(|c| !e_quente(*c)).unwrap_or(base);
    let referencia = ajustado(vizinho, &sobre);
    Paleta { selecao, mouse, referencia, previa: cor_da_previa(cena), alfa_previa: alfa_da_previa(def), escuro: def.dark, alto_contraste: alto_contraste(def), intensidade: cena.intensidade.clamp(0.5, 2.) }
}

/// Matiz da prévia: verde, separado do frio da seleção e do tom das peças.
const MATIZ_PREVIA: f32 = 145.;

/// O verde claro ou o escuro, o que mais se separa do fundo da vista.
fn cor_da_previa(cena: &Cena) -> Rgb {
    let pior = |c: Rgb| contraste(c, cena.fundo_alto).min(contraste(c, cena.fundo_baixo));
    let (claro, escuro) = (de_hsv(MATIZ_PREVIA, 0.85, 0.75), de_hsv(MATIZ_PREVIA, 0.85, 0.35));
    if pior(claro) >= pior(escuro) {
        claro
    } else {
        escuro
    }
}

/// Opacidade do volume da prévia; a peça original fica opaca.
pub fn alfa_da_previa(def: &ThemeDef) -> f32 {
    if alto_contraste(def) {
        0.5
    } else if def.dark {
        0.42
    } else {
        0.38
    }
}

impl Paleta {
    pub fn traco(&self, e: Estado) -> Traco {
        match e {
            Estado::Mouse => self.mouse,
            Estado::Selecionado => self.selecao,
            Estado::Referencia => self.referencia,
        }
    }

    pub fn cor(&self, e: Estado) -> Color32 {
        cor32(self.traco(e).cor)
    }

    /// Opacidade do véu, sempre com o material visível; sem véu no tema de contraste.
    pub fn veu(&self, e: Estado, o: Entidade) -> f32 {
        let (claro, escuro) = match (o, e) {
            (Entidade::Aresta, _) => return 0.,
            (Entidade::Face, Estado::Mouse) => (0.04, 0.06),
            (Entidade::Face, Estado::Selecionado) => (0.08, 0.12),
            (Entidade::Face, Estado::Referencia) => (0.06, 0.09),
            (Entidade::Plano, Estado::Mouse) => (0.03, 0.05),
            (Entidade::Plano, Estado::Selecionado) => (0.06, 0.09),
            (Entidade::Plano, Estado::Referencia) => (0.05, 0.08),
        };
        if self.alto_contraste {
            return 0.;
        }
        ((if self.escuro { escuro } else { claro }) * self.intensidade).min(0.2)
    }

    /// Espessura do contorno: o mouse em cima é sempre mais fino que o escolhido.
    pub fn largura(&self, e: Estado, o: Entidade) -> f32 {
        let l: f32 = match (o, e) {
            (Entidade::Face, Estado::Mouse) => 1.5,
            (Entidade::Face, _) => 2.,
            (Entidade::Aresta, Estado::Mouse) => 2.,
            (Entidade::Aresta, _) => 2.5,
            (Entidade::Plano, Estado::Mouse) => 1.,
            (Entidade::Plano, _) => 1.5,
        };
        if self.alto_contraste {
            l.max(3.)
        } else {
            l * self.intensidade.clamp(0.8, 1.5)
        }
    }

    /// Contorno de apoio: no escolhido sempre (distingue sem depender de cor), no resto só quando a
    /// cor sozinha não lê. Devolve a cor e quanto ele passa do traço.
    pub fn halo(&self, e: Estado) -> Option<(Color32, f32)> {
        let t = self.traco(e);
        let [r, g, b] = t.halo;
        match (e, t.duplo) {
            (_, true) => Some((cor32([r, g, b]), 2.)),
            (Estado::Selecionado, false) => Some((crate::theme::cor_com_alfa([r, g, b], 150), 2.5)),
            _ => None,
        }
    }
}

/// Etiqueta e cota sobre o 3D: fundo do campo do tema, texto do tema e borda na cor do papel.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Etiqueta {
    pub fundo: Color32,
    pub texto: Color32,
    pub borda: Color32,
}

pub fn etiqueta(def: &ThemeDef, papel: Rgb) -> Etiqueta {
    let c = crate::theme::cor_com_alfa;
    // tema da pessoa com texto fraco sobre o campo: preto ou branco, o que ler
    let texto = if contraste(def.text, def.field) >= 4.5 {
        def.text
    } else if contraste(BRANCO, def.field) > contraste(PRETO, def.field) {
        BRANCO
    } else {
        PRETO
    };
    Etiqueta { fundo: c(def.field, 242), texto: c(texto, 255), borda: c(mistura(def.field, papel, 0.6), 255) }
}

pub(crate) fn tema_atual() -> ThemeDef {
    crate::theme::current().unwrap_or_else(crate::theme::default_def)
}

/// A etiqueta do tema em uso, com a borda no papel dado.
pub fn etiqueta_atual(papel: Rgb) -> Etiqueta {
    etiqueta(&tema_atual(), papel)
}

/// Luz do brilho do mouse: clareia o painel no escuro, destaque bem fraco no claro.
pub fn luz(def: &ThemeDef) -> Color32 {
    let (c, a) = if def.dark { (mistura(def.panel, BRANCO, 0.6), 18) } else { (def.accent, 13) };
    crate::theme::cor_com_alfa(c, if alto_contraste(def) { 0 } else { a })
}

static CENA: RwLock<Option<Cena>> = RwLock::new(None);

/// Chamado a cada quadro pela janela: fundo real, cor da peça e intensidade escolhida.
pub fn definir_cena(fundo_alto: Rgb, fundo_baixo: Rgb, peca: Rgb, intensidade: f32) {
    if let Ok(mut g) = CENA.write() {
        *g = Some(Cena { fundo_alto, fundo_baixo, peca, intensidade });
    }
}

/// O fundo, a peça e a intensidade em uso; antes do primeiro quadro, os do tema.
pub(crate) fn cena_atual() -> Cena {
    CENA.read().ok().and_then(|g| *g).unwrap_or_else(|| {
        let def = tema_atual();
        Cena { fundo_alto: def.bg_top, fundo_baixo: def.bg_bottom, peca: def.peca.unwrap_or(crate::theme::PECA_PADRAO), intensidade: 1. }
    })
}

/// A paleta do tema em uso sobre a cena em uso.
pub fn atual() -> Paleta {
    paleta(&tema_atual(), &cena_atual())
}

pub fn cor32(c: Rgb) -> Color32 {
    crate::theme::cor_de(c)
}

/// Cor de um papel para os vértices da cena 3D.
pub fn linear(c: Rgb, a: f32) -> [f32; 4] {
    [c[0] as f32 / 255., c[1] as f32 / 255., c[2] as f32 / 255., a]
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Fundos que a pessoa pode escolher, separados do tema.
    const FUNDOS: [Rgb; 7] = [BRANCO, PRETO, [128, 128, 128], [255, 0, 0], [255, 255, 0], [0, 255, 0], [0, 0, 255]];

    fn antigo() -> ThemeDef {
        // tema gravado antes dos campos de estilo: só as cores-chave
        serde_json::from_str(r#"{"name":"Meu tema","dark":false,"panel":[230,230,230],"window":[240,240,240],"field":[255,255,255],"text":[20,20,20],"accent":[240,150,20],"band_a":[230,230,230],"band_b":[220,220,220],"bg_top":[250,250,250],"bg_bottom":[210,210,215]}"#).expect("JSON antigo abre")
    }

    fn temas() -> Vec<ThemeDef> {
        let mut t = crate::theme::builtin();
        t.push(antigo());
        t
    }

    /// Traço legível sobre `s`: pela própria cor, ou pelo contorno duplo.
    fn le(t: Traco, s: Rgb) -> bool {
        contraste(t.cor, s) >= CONTRASTE_TRACO || (t.duplo && contraste(t.halo, s).max(contraste(t.cor, s)) >= CONTRASTE_TRACO)
    }

    const ESTADOS: [Estado; 3] = [Estado::Selecionado, Estado::Mouse, Estado::Referencia];

    #[test]
    fn selecao_le_sobre_fundo_e_peca_em_todos_os_temas() {
        for def in temas() {
            let peca = def.peca.unwrap_or(crate::theme::PECA_PADRAO);
            let p = paleta(&def, &Cena { fundo_alto: def.bg_top, fundo_baixo: def.bg_bottom, peca, intensidade: 1. });
            for e in ESTADOS {
                let t = p.traco(e);
                for s in [def.bg_top, def.bg_bottom, peca] {
                    assert!(le(t, s), "{} {e:?}: {t:?} sobre {s:?}", def.name);
                }
                assert!(contraste(t.cor, t.halo) >= CONTRASTE_TRACO, "{}: contorno duplo se separa", def.name);
                assert!(!e_quente(t.cor), "{} {e:?}: {:?} é laranja", def.name, t.cor);
            }
        }
    }

    #[test]
    fn qualquer_fundo_e_peca_colorida_continuam_legiveis() {
        for def in temas() {
            for fundo in FUNDOS {
                for peca in [crate::theme::PECA_PADRAO, [30, 30, 30], [240, 240, 240], [230, 120, 20]] {
                    let p = paleta(&def, &Cena { fundo_alto: fundo, fundo_baixo: fundo, peca, intensidade: 1. });
                    for e in ESTADOS {
                        let t = p.traco(e);
                        assert!(le(t, fundo) && le(t, peca), "{} fundo {fundo:?} peça {peca:?} {e:?}: {t:?}", def.name);
                    }
                }
            }
            let e = etiqueta(&def, def.accent);
            assert!(contraste([e.texto.r(), e.texto.g(), e.texto.b()], def.field) >= 4.5, "{}", def.name);
        }
    }

    /// Distância entre cores pesada pela visão (aproximação "redmean"), de 0 a cerca de 765.
    fn distancia(a: Rgb, b: Rgb) -> f32 {
        let r = (a[0] as f32 + b[0] as f32) / 2.;
        let [x, y, z] = [0, 1, 2].map(|i| (a[i] as f32 - b[i] as f32).powi(2));
        ((2. + r / 256.) * x + 4. * y + (2. + (255. - r) / 256.) * z).sqrt()
    }

    #[test]
    fn original_selecao_e_previa_se_distinguem_em_todos_os_temas() {
        for def in temas() {
            let peca = def.peca.unwrap_or(crate::theme::PECA_PADRAO);
            let p = paleta(&def, &Cena { fundo_alto: def.bg_top, fundo_baixo: def.bg_bottom, peca, intensidade: 1. });
            assert!(distancia(p.previa, p.selecao.cor) >= 100., "{}: prévia {:?} e seleção {:?}", def.name, p.previa, p.selecao.cor);
            assert!(distancia(p.previa, peca) >= 100., "{}: prévia {:?} e peça {peca:?}", def.name, p.previa);
            // o véu da prévia por cima da peça precisa mudar a cor dela
            assert!(distancia(mistura(peca, p.previa, p.alfa_previa), peca) >= 60., "{}: prévia sobre a peça", def.name);
            for fundo in [def.bg_top, def.bg_bottom] {
                assert!(contraste(p.previa, fundo) >= 2., "{}: borda da prévia sobre {fundo:?}", def.name);
            }
            assert!((0.3..=0.5).contains(&p.alfa_previa), "{}: deixa ver a peça atrás", def.name);
        }
    }

    #[test]
    fn destaque_laranja_ou_amarelo_vira_tom_frio() {
        for def in temas().into_iter().filter(|d| e_quente(d.accent)) {
            assert!(!e_quente(tom_base(&def)), "{}", def.name);
        }
        assert!(temas().iter().any(|d| e_quente(d.accent)), "há tema quente para provar");
    }

    #[test]
    fn mouse_em_cima_e_mais_discreto_que_selecionar() {
        for def in temas() {
            let p = paleta(&def, &Cena { fundo_alto: def.bg_top, fundo_baixo: def.bg_bottom, peca: crate::theme::PECA_PADRAO, intensidade: 1. });
            for o in [Entidade::Face, Entidade::Aresta, Entidade::Plano] {
                assert!(p.largura(Estado::Mouse, o) < p.largura(Estado::Selecionado, o) || p.alto_contraste, "{}", def.name);
                assert!(p.veu(Estado::Mouse, o) <= p.veu(Estado::Selecionado, o));
                assert!(p.veu(Estado::Selecionado, o) <= 0.12, "material visível");
            }
        }
    }
}
