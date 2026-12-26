// SPDX-License-Identifier: LGPL-2.1-or-later
//! Temas da interface: cores dos painéis, janelas, texto, destaque, faixas da barra e fundo da
//! viewport. Doze temas prontos e os do usuário (arquivos .json em
//! %APPDATA%\Fenkra\temas — uma extensão é só um arquivo desses).

use eframe::egui::{self, Color32, Stroke};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::RwLock;
use crate::acessibilidade::{cor_estado, cor_papel, paleta_segura, Estado, Papel};

/// Contorno dos painéis e janelas: fino ou nenhum.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Contorno {
    #[default]
    Fino,
    Nenhum,
}

/// Conjunto de fontes do tema. `Padrao` mantém a fonte atual da interface.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Fonte {
    #[default]
    Padrao,
    /// IBM Plex Sans (texto e títulos) e IBM Plex Mono (valores)
    Prancheta,
    /// Barlow (texto), Barlow Condensed (títulos) e JetBrains Mono (valores)
    Cianotipia,
    /// Fenkra Título (só nos títulos); texto corrido e valores seguem na fonte padrão
    Fenkra,
}

fn d_canto() -> u8 {
    6
}
fn d_densidade() -> f32 {
    1.0
}
fn d_sombra() -> bool {
    true
}

/// Cor da face da peça quando o corpo usa a cor padrão do documento.
pub const PECA_PADRAO: [u8; 3] = [178, 180, 226];

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ThemeDef {
    pub name: String,
    pub dark: bool,
    /// fundo dos painéis, das janelas e dos campos
    pub panel: [u8; 3],
    pub window: [u8; 3],
    pub field: [u8; 3],
    pub text: [u8; 3],
    /// cor de destaque (seleção, botões ativos, links)
    pub accent: [u8; 3],
    /// faixas alternadas dos blocos da barra de comandos
    pub band_a: [u8; 3],
    pub band_b: [u8; 3],
    /// fundo da viewport (degradê)
    pub bg_top: [u8; 3],
    pub bg_bottom: [u8; 3],
    // ---- estilo completo; temas antigos em JSON não têm estes campos e caem nos padrões ----
    /// raio dos cantos dos botões e campos (0 = reto); janelas e menus derivam dele
    #[serde(default = "d_canto")]
    pub canto: u8,
    #[serde(default)]
    pub contorno: Contorno,
    /// fator dos espaçamentos (1 = padrão; menor = mais compacto)
    #[serde(default = "d_densidade")]
    pub densidade: f32,
    /// sombra sob janelas e menus
    #[serde(default = "d_sombra")]
    pub sombra: bool,
    /// cor das linhas de separação e contornos (padrão: mistura de painel e texto)
    #[serde(default)]
    pub linha: Option<[u8; 3]>,
    /// cor da face da peça na viewport (padrão: a do documento)
    #[serde(default)]
    pub peca: Option<[u8; 3]>,
    /// cor das arestas da peça
    #[serde(default)]
    pub aresta: Option<[u8; 3]>,
    /// cor de links e destaques de texto (padrão: o destaque)
    #[serde(default)]
    pub texto_destaque: Option<[u8; 3]>,
    /// ícones: cor da base do desenho e cor do resultado (padrão: texto e destaque)
    #[serde(default)]
    pub icone_base: Option<[u8; 3]>,
    #[serde(default)]
    pub icone_resultado: Option<[u8; 3]>,
    /// conjunto de fontes (corpo, títulos e valores)
    #[serde(default)]
    pub fonte: Fonte,
    /// fios de arabesco nos separadores da tela inicial e nos estados vazios (B314)
    #[serde(default)]
    pub arabesco: bool,
    // ---- B596: acabamento da Forja e da Prancheta Viva; sem estes campos o tema fica como era ----
    /// cor do botão principal cheio (padrão: o destaque)
    #[serde(default)]
    pub principal: Option<[u8; 3]>,
    /// título de painel em linha de cota, com a linha, o ponto e as marcas nesta cor (padrão: título simples)
    #[serde(default)]
    pub titulo_cota: Option<[u8; 3]>,
    /// item ativo da árvore com fundo cheio e barra na cor do botão principal
    #[serde(default)]
    pub item_marcado: bool,
}

fn hex(v: u32) -> [u8; 3] {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

fn mixa(a: [u8; 3], b: [u8; 3], k: f32) -> [u8; 3] {
    let m = |i: usize| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * k).round() as u8;
    [m(0), m(1), m(2)]
}

/// Monta um tema pronto a partir das cores-chave; o resto (janela, campo, faixas, degradê) deriva delas.
#[allow(clippy::too_many_arguments)]
fn tema(name: &str, dark: bool, fundo: u32, painel: u32, texto: u32, destaque: u32, linha: u32, peca: u32, canto: u8, sombra: bool, densidade: f32) -> ThemeDef {
    let (fundo, painel, texto, destaque, linha, peca) = (hex(fundo), hex(painel), hex(texto), hex(destaque), hex(linha), hex(peca));
    let (branco, preto) = ([255; 3], [0; 3]);
    let (window, field) = if dark { (mixa(painel, texto, 0.05), mixa(painel, preto, 0.35)) } else { (mixa(painel, branco, 0.45), mixa(painel, branco, 0.8)) };
    let (bg_top, bg_bottom) = if dark { (mixa(fundo, branco, 0.06), mixa(fundo, preto, 0.25)) } else { (mixa(fundo, branco, 0.5), fundo) };
    ThemeDef {
        name: name.into(),
        dark,
        panel: painel,
        window,
        field,
        text: texto,
        accent: destaque,
        band_a: painel,
        band_b: mixa(painel, texto, 0.07),
        bg_top,
        bg_bottom,
        canto,
        contorno: Contorno::Fino,
        densidade,
        sombra,
        linha: Some(linha),
        peca: Some(peca),
        aresta: Some(mixa(peca, preto, 0.8)),
        texto_destaque: Some(destaque),
        icone_base: Some(texto),
        icone_resultado: Some(destaque),
        fonte: if dark && canto > 0 { Fonte::Cianotipia } else if canto == 0 { Fonte::Prancheta } else { Fonte::Padrao },
        arabesco: false,
        principal: None,
        titulo_cota: None,
        item_marcado: false,
    }
}

/// Nome do tema Fênix, o único que liga o arabesco.
pub const FENIX: &str = "Fênix";

/// O tema em uso liga o arabesco?
pub fn arabesco_ativo() -> bool {
    current().is_some_and(|d| d.arabesco)
}

/// Nome do tema padrão (e do que recebe quem tinha um tema removido).
pub const PADRAO: &str = "Prancheta Fria";

/// Temas prontos: duas opções neutras e dez com estilo próprio (cantos, contornos, densidade, sombra e peça).
pub fn builtin() -> Vec<ThemeDef> {
    let neutro = |name: &str, dark: bool, panel: [u8; 3], window: [u8; 3], field: [u8; 3], text: [u8; 3], accent: [u8; 3], band_a: [u8; 3], band_b: [u8; 3], bg_top: [u8; 3], bg_bottom: [u8; 3]| ThemeDef {
        name: name.into(),
        dark,
        panel,
        window,
        field,
        text,
        accent,
        band_a,
        band_b,
        bg_top,
        bg_bottom,
        canto: 6,
        contorno: Contorno::Fino,
        densidade: 1.0,
        sombra: true,
        linha: None,
        peca: None,
        aresta: None,
        texto_destaque: None,
        icone_base: None,
        icone_resultado: None,
        fonte: Fonte::Padrao,
        arabesco: false,
        principal: None,
        titulo_cota: None,
        item_marcado: false,
    };
    vec![
        // fundo da viewport, painel, texto, destaque, linha, peça, canto, sombra, densidade
        // texto e destaque são escuros e, em 24 px, base e resultado do ícone viravam uma cor só:
        // a base clareia para o resultado se destacar pelo tom
        ThemeDef { icone_base: Some(hex(0x7F8E97)), ..tema("Prancheta Fria", false, 0xE5EBEE, 0xE5EBEE, 0x16242E, 0x0B6F8E, 0xAEBDC5, 0xA9B8C1, 0, false, 0.92) },
        tema("Prancheta Papel", false, 0xEEEEE9, 0xEEEEE9, 0x1B1C1E, 0xC23A1E, 0xB9B9B2, 0xB4BCC4, 0, false, 0.92),
        tema("Prancheta Noturna", true, 0x23272B, 0x23272B, 0xE4E3DC, 0xF08A5D, 0x4A5056, 0x7C8791, 0, false, 0.92),
        tema("Cianotipia Azul", true, 0x14405F, 0x0F324C, 0xEAF2F8, 0xFFD166, 0x2C6088, 0x7E97AB, 2, true, 1.0),
        tema("Cianotipia Petróleo", true, 0x10474A, 0x0B3538, 0xE9F5F1, 0xFFB86B, 0x2B6F70, 0x7FA39C, 2, true, 1.0),
        tema("Cianotipia Noturna", true, 0x1A2330, 0x131A24, 0xDDE5EE, 0x7FD1E8, 0x3A4A5E, 0x8593A4, 2, true, 1.0),
        tema("Cianotipia Sépia", true, 0x3B2A22, 0x2C1F19, 0xF3E9DC, 0xEDB26F, 0x6B5245, 0xB39C84, 2, true, 1.0),
        // B314: fundo calmo de papel quente, texto grafite e um só acento (brasa); o arabesco fica
        // nos separadores e nos estados vazios, nunca na área de trabalho
        ThemeDef { arabesco: true, icone_base: Some(hex(0x7A6E66)), ..tema(FENIX, false, 0xE9E3DB, 0xEFEAE3, 0x2A2321, 0xB4461E, 0xCDC3B8, 0xA39384, 4, false, 1.0) },
        neutro("Escuro", true, [27, 29, 33], [32, 34, 39], [14, 15, 18], [225, 228, 234], [70, 140, 230], [30, 32, 37], [40, 43, 50], [74, 84, 100], [26, 29, 34]),
        ThemeDef { peca: Some([118, 122, 170]), ..neutro("Claro", false, [238, 240, 243], [248, 249, 251], [255, 255, 255], [24, 28, 34], [30, 110, 220], [228, 231, 236], [240, 242, 246], [214, 222, 232], [158, 170, 186]) },
        // B596: grafite quente. A brasa fica no botão principal e na marca do título; o destaque é
        // aço frio porque ele também pinta seleção, prévia e item ativo, que nunca são laranja (B608)
        ThemeDef {
            fonte: Fonte::Fenkra,
            icone_base: Some(hex(0x9A918A)),
            icone_resultado: Some(hex(0xEDE5DA)),
            principal: Some(hex(0xF5793B)),
            titulo_cota: Some(hex(0xF5793B)),
            item_marcado: true,
            ..tema("Forja", true, 0x2E2A28, 0x1F1C1A, 0xEDE5DA, 0x6FA3BF, 0x4A423D, 0xA8A09A, 6, true, 1.0)
        },
        // B596: papel, tinta azul e cota laranja
        ThemeDef {
            fonte: Fonte::Fenkra,
            icone_base: Some(hex(0x728595)),
            principal: Some(hex(0x245EEA)),
            titulo_cota: Some(hex(0xE8501F)),
            item_marcado: true,
            ..tema("Prancheta Viva", false, 0xEFEADD, 0xF7F5EC, 0x192F42, 0x245EEA, 0xB9C0C4, 0x9EA3A8, 4, true, 1.0)
        },
    ]
}

/// O tema padrão.
pub fn default_def() -> ThemeDef {
    builtin().into_iter().find(|t| t.name == PADRAO).expect("tema padrão existe")
}

/// Pasta dos temas do usuário.
pub fn user_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Fenkra").join("temas"))
}

static USER: RwLock<Vec<ThemeDef>> = RwLock::new(Vec::new());
static CURRENT: RwLock<Option<ThemeDef>> = RwLock::new(None);

/// Relê os temas do usuário (cada .json da pasta).
pub fn reload_user() -> usize {
    let mut v = vec![];
    if let Some(d) = user_dir() {
        if let Ok(rd) = std::fs::read_dir(&d) {
            for e in rd.flatten() {
                if e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("json")) {
                    if let Some(t) = std::fs::read_to_string(e.path()).ok().and_then(|s| serde_json::from_str::<ThemeDef>(&s).ok()) {
                        v.push(t);
                    }
                }
            }
        }
    }
    let n = v.len();
    if let Ok(mut g) = USER.write() {
        *g = v;
    }
    n
}

/// Todos os temas (prontos + do usuário).
pub fn all() -> Vec<ThemeDef> {
    let mut v = builtin();
    if let Ok(g) = USER.read() {
        v.extend(g.iter().cloned());
    }
    v
}

pub fn find(name: &str) -> Option<ThemeDef> {
    all().into_iter().find(|t| t.name == name)
}

/// Tema em uso (para as faixas da barra e outras pinturas).
pub fn current() -> Option<ThemeDef> {
    CURRENT.read().ok().and_then(|g| g.clone())
}

/// Grava o tema atual como modelo editável na pasta do usuário; devolve o caminho.
pub fn export_template(def: &ThemeDef) -> Result<PathBuf, String> {
    let d = user_dir().ok_or("pasta de configuração não encontrada")?;
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let mut t = def.clone();
    t.name = format!("{} (meu)", def.name);
    let p = d.join(format!("{}.json", t.name.replace(['/', '\\', ':'], "_")));
    std::fs::write(&p, serde_json::to_string_pretty(&t).unwrap_or_default()).map_err(|e| e.to_string())?;
    reload_user();
    Ok(p)
}

static BASE_FONTS: RwLock<Option<egui::FontDefinitions>> = RwLock::new(None);
static FONTE_ATUAL: RwLock<Option<Fonte>> = RwLock::new(None);
static REV: AtomicU64 = AtomicU64::new(1);

/// Guarda as fontes do sistema (com símbolos) que servem de reserva sob as fontes do tema.
/// Chamada uma vez na partida; as fontes só são carregadas no `apply`, ao trocar de tema.
pub fn set_base_fonts(f: egui::FontDefinitions) {
    if let Ok(mut g) = BASE_FONTS.write() {
        *g = Some(f);
    }
    if let Ok(mut g) = FONTE_ATUAL.write() {
        *g = None;
    }
}

/// Número que muda a cada troca de tema (para quem guarda cache de cor, como os ícones).
pub fn theme_rev() -> u64 {
    REV.load(Ordering::Relaxed)
}

/// Cores dos ícones do tema em uso: (base, resultado).
pub fn icon_colors() -> ([u8; 3], [u8; 3]) {
    match current() {
        Some(d) => cores_dos_icones(&d),
        None => ([225, 228, 234], [70, 140, 230]),
    }
}

/// Base e resultado do tema, garantidos legíveis (3:1) no painel e nas janelas.
pub fn cores_dos_icones(d: &ThemeDef) -> ([u8; 3], [u8; 3]) {
    let fundos = [d.panel, d.window];
    (legivel(d.icone_base.unwrap_or(d.text), fundos), legivel(d.icone_resultado.unwrap_or(d.accent), fundos))
}

/// A cor do tema, clareada ou escurecida só o necessário para ter 3:1 nos dois fundos.
fn legivel(cor: [u8; 3], fundos: [[u8; 3]; 2]) -> [u8; 3] {
    let basta = |c| fundos.iter().all(|&f| crate::acessibilidade::contraste(c, f) >= 3.0);
    let polo = if crate::acessibilidade::luminancia(fundos[0]) < 0.18 { [255; 3] } else { [0; 3] };
    (0..=25).map(|i| mixa(cor, polo, i as f32 / 25.0)).find(|&c| basta(c)).unwrap_or(polo)
}

/// Cor da face da peça e das arestas definidas pelo tema (None = usa a do documento / padrão da cena).
pub fn piece_colors() -> (Option<[u8; 3]>, Option<[u8; 3]>) {
    current().map(|d| (d.peca, d.aresta)).unwrap_or((None, None))
}

fn font_data(bytes: &'static [u8]) -> std::sync::Arc<egui::FontData> {
    std::sync::Arc::new(egui::FontData::from_static(bytes))
}

/// Monta as definições de fonte do conjunto, com as de reserva (símbolos, ícones) por baixo.
fn fonts_for(f: Fonte, base: &egui::FontDefinitions) -> egui::FontDefinitions {
    let mut fd = base.clone();
    let lista: &[(&str, &'static [u8])] = match f {
        Fonte::Padrao => return fd,
        // só a família de título é nova; o que faltar nela cai na fonte de sempre
        Fonte::Fenkra => {
            let mut familia = vec!["tema_titulo".to_string()];
            familia.extend(fd.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default());
            fd.font_data.insert("tema_titulo".into(), font_data(include_bytes!("../../../assets/fonts/FenkraTitulo-SemiBold.ttf")));
            fd.families.insert(egui::FontFamily::Name(TITULO.into()), familia);
            return fd;
        }
        Fonte::Prancheta => &[
            ("tema_corpo", include_bytes!("../../../assets/fonts/IBMPlexSans-Regular.ttf")),
            ("tema_titulo", include_bytes!("../../../assets/fonts/IBMPlexSans-SemiBold.ttf")),
            ("tema_valor", include_bytes!("../../../assets/fonts/IBMPlexMono-Regular.ttf")),
        ],
        Fonte::Cianotipia => &[
            ("tema_corpo", include_bytes!("../../../assets/fonts/Barlow-Regular.ttf")),
            ("tema_titulo", include_bytes!("../../../assets/fonts/BarlowCondensed-SemiBold.ttf")),
            ("tema_valor", include_bytes!("../../../assets/fonts/JetBrainsMono-Medium.ttf")),
        ],
    };
    for (k, b) in lista {
        fd.font_data.insert((*k).into(), font_data(b));
    }
    let reserva_prop = fd.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default();
    let reserva_mono = fd.families.get(&egui::FontFamily::Monospace).cloned().unwrap_or_default();
    let com = |first: &str, rest: &[String]| -> Vec<String> {
        let mut v = vec![first.to_string()];
        v.extend(rest.iter().cloned());
        v
    };
    fd.families.insert(egui::FontFamily::Proportional, com("tema_corpo", &reserva_prop));
    fd.families.insert(egui::FontFamily::Monospace, com("tema_valor", &reserva_mono));
    fd.families.insert(egui::FontFamily::Name(TITULO.into()), com("tema_titulo", &reserva_prop));
    fd
}

/// Família dos títulos (cai na proporcional quando o tema não define uma).
const TITULO: &str = "tema_titulo";

fn apply_fonts(ctx: &egui::Context, f: Fonte) {
    if FONTE_ATUAL.read().ok().is_some_and(|g| *g == Some(f)) {
        return;
    }
    let Some(base) = BASE_FONTS.read().ok().and_then(|g| g.clone()) else { return };
    ctx.set_fonts(fonts_for(f, &base));
    if let Ok(mut g) = FONTE_ATUAL.write() {
        *g = Some(f);
    }
}

fn c(x: [u8; 3]) -> Color32 {
    Color32::from_rgb(x[0], x[1], x[2])
}

fn mix(a: [u8; 3], b: [u8; 3], k: f32) -> Color32 {
    let m = |i: usize| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * k).round() as u8;
    Color32::from_rgb(m(0), m(1), m(2))
}

/// Cores e traços da interface para um tema.
pub fn visuais(def: &ThemeDef) -> egui::Visuals {
    let mut v = if def.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    let linha = def.linha.unwrap_or_else(|| mixa(def.panel, def.text, 0.16));
    let linha_fraca = if def.linha.is_some() { linha } else { mixa(def.panel, def.text, 0.12) };
    let fino = def.contorno == Contorno::Fino;
    let canto = def.canto.min(16);
    let (r_widget, r_janela, r_menu) = if canto == 0 { (0, 0, 0) } else { (canto, canto + 4, canto + 2) };
    v.panel_fill = c(def.panel);
    v.window_fill = c(def.window);
    v.extreme_bg_color = c(def.field);
    v.faint_bg_color = mix(def.panel, def.text, 0.05);
    v.code_bg_color = mix(def.panel, def.text, 0.08);
    v.override_text_color = Some(c(def.text));
    // texto de ajuda dos painéis (`.weak()`): o padrão do egui (60% do texto) sumia no tema claro
    v.weak_text_color = Some(c(texto_fraco(def)));
    v.hyperlink_color = c(def.texto_destaque.unwrap_or(def.accent));
    v.selection.bg_fill = mix(def.panel, def.accent, if def.dark { 0.55 } else { 0.35 });
    // foco do teclado: o egui o desenha com este traço; 2 px cumprem os 3:1 de componente (B321)
    v.selection.stroke = Stroke::new(2., c(def.accent));
    v.window_stroke = if fino { Stroke::new(1., c(linha)) } else { Stroke::NONE };
    v.window_corner_radius = egui::CornerRadius::same(r_janela);
    v.menu_corner_radius = egui::CornerRadius::same(r_menu);
    if !def.sombra {
        v.window_shadow = egui::Shadow::NONE;
        v.popup_shadow = egui::Shadow::NONE;
    }
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = c(def.panel);
    w.noninteractive.weak_bg_fill = c(def.panel);
    w.noninteractive.bg_stroke = if fino { Stroke::new(1., c(linha_fraca)) } else { Stroke::NONE };
    w.noninteractive.fg_stroke = Stroke::new(1., mix(def.panel, def.text, 0.85));
    // campos e caixas de marcar sempre visíveis: preenchimento e contorno com contraste
    w.inactive.bg_fill = mix(def.panel, def.text, if def.dark { 0.16 } else { 0.10 });
    w.inactive.weak_bg_fill = mix(def.panel, def.text, 0.07);
    w.inactive.bg_stroke = Stroke::new(1., if def.linha.is_some() { mix(linha, def.text, 0.25) } else { mix(def.panel, def.text, if def.dark { 0.30 } else { 0.28 }) });
    w.inactive.fg_stroke = Stroke::new(1., c(def.text));
    w.hovered.bg_fill = mix(def.panel, def.accent, 0.28);
    w.hovered.weak_bg_fill = mix(def.panel, def.accent, 0.22);
    w.hovered.bg_stroke = Stroke::new(1., mix(def.panel, def.accent, 0.7));
    w.hovered.fg_stroke = Stroke::new(1.5, c(def.text));
    w.active.bg_fill = mix(def.panel, def.accent, 0.45);
    w.active.weak_bg_fill = mix(def.panel, def.accent, 0.4);
    w.active.bg_stroke = Stroke::new(1., c(def.accent));
    w.open.bg_fill = mix(def.panel, def.accent, 0.2);
    w.open.weak_bg_fill = mix(def.panel, def.accent, 0.16);
    for x in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        x.corner_radius = egui::CornerRadius::same(r_widget);
    }
    v
}

/// Aplica o tema na interface: cores, cantos, contornos, densidade, sombra e fontes.
/// As fontes só são trocadas quando o conjunto muda (nunca por quadro).
pub fn apply(ctx: &egui::Context, def: &ThemeDef) {
    // o egui guarda um estilo para o tema claro e outro para o escuro e escolhe pelo do sistema:
    // sem fixar a preferência, o tema escolhido podia cair no estilo que a tela não usa (B335)
    ctx.set_theme(if def.dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
    ctx.set_visuals(visuais(def));
    // densidade: escala os espaçamentos a partir dos padrões do egui (não acumula entre trocas)
    let k = def.densidade.clamp(0.7, 1.4);
    // o fator de fonte da acessibilidade, já aplicado, não se perde na troca de tema
    let escala = ctx.global_style().text_styles.get(&egui::TextStyle::Body).map_or(1., |f| f.size / egui::Style::default().text_styles[&egui::TextStyle::Body].size);
    let base = egui::Style::default();
    let titulo = if def.fonte == Fonte::Padrao { egui::FontFamily::Proportional } else { egui::FontFamily::Name(TITULO.into()) };
    ctx.global_style_mut(|s| {
        // na grade do egui (1/32 de ponto): a densidade dava 3,3 pontos, e o que vinha depois de um
        // quadro caía fora da grade (linha laranja "Unaligned" e texto borrado)
        use egui::emath::GuiRounding as _;
        s.spacing.item_spacing = (base.spacing.item_spacing * k).round_ui();
        s.spacing.button_padding = (base.spacing.button_padding * k).round_ui();
        s.spacing.window_margin = egui::Margin::same((base.spacing.window_margin.left as f32 * k).round() as i8);
        s.spacing.menu_margin = egui::Margin::same((base.spacing.menu_margin.left as f32 * k).round() as i8);
        // a alça da rolagem fica à vista mesmo sem o cursor: é o sinal de que o painel continua
        s.spacing.scroll.dormant_handle_opacity = 0.55;
        s.spacing.scroll.floating_width = 4.;
        // a barra tem faixa própria: campos e botões da borda direita não ficam embaixo dela
        s.spacing.scroll.floating_allocated_width = 8.;
        // B601: escala única de letra (título, controle, auxiliar); nada abaixo de 12 px a 100%
        for (ts, f) in s.text_styles.iter_mut() {
            if let Some(t) = tamanho_de_letra(ts) {
                f.size = t * escala;
            }
        }
        if let Some(h) = s.text_styles.get_mut(&egui::TextStyle::Heading) {
            h.family = titulo;
        }
    });
    apply_fonts(ctx, def.fonte);
    let mudou = current().is_none_or(|a| a != *def);
    if let Ok(mut g) = CURRENT.write() {
        *g = Some(def.clone());
    }
    if mudou {
        REV.fetch_add(1, Ordering::Relaxed);
    }
}

/// Cor do texto auxiliar: o texto puxado para o fundo do painel até onde ainda lê com 5,5:1 sobre
/// painel, janela e campo.
pub fn texto_fraco(d: &ThemeDef) -> [u8; 3] {
    let le = |c: [u8; 3]| [d.panel, d.window, d.field].iter().all(|&f| crate::acessibilidade::contraste(c, f) >= 5.5);
    (0..=6).rev().map(|i| mixa(d.text, d.panel, i as f32 / 20.0)).find(|&c| le(c)).unwrap_or(d.text)
}

/// Tamanho de cada papel de letra a 100%; o que não está aqui segue o padrão da biblioteca.
pub fn tamanho_de_letra(t: &egui::TextStyle) -> Option<f32> {
    match t {
        egui::TextStyle::Heading => Some(16.),
        egui::TextStyle::Small => Some(12.),
        _ => None,
    }
}

/// Cor de tela a partir de um papel calculado (`estilo`): a conversão mora no tema.
pub fn cor_de(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// O mesmo com opacidade (0 a 255).
pub fn cor_com_alfa(c: [u8; 3], a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], a)
}

/// Cor de destaque cheia do tema (botões ativos, ícones de cabeçalho); sem tema, a da seleção.
pub fn accent(v: &egui::Visuals) -> Color32 {
    current().map(|d| c(d.accent)).unwrap_or(v.selection.stroke.color)
}

/// Cor de status legível no fundo do painel: no claro, escurece (verde/amarelo claros somem).
pub fn readable(col: Color32, v: &egui::Visuals) -> Color32 {
    if v.dark_mode { col } else { col.lerp_to_gamma(Color32::BLACK, 0.45) }
}

/// Cor do botão principal cheio: a do tema ou, sem ela, o destaque.
pub fn cor_principal(v: &egui::Visuals) -> Color32 {
    current().and_then(|d| d.principal).map(c).unwrap_or_else(|| accent(v))
}

/// Tema para escrever direto sobre a vista quando o texto do tema em uso não lê no fundo dela (tema
/// escuro com fundo branco, por exemplo). `None` quando já lê: nada muda.
pub fn para_fundo(fundo: [u8; 3]) -> Option<ThemeDef> {
    adaptado(&current()?, fundo)
}

fn adaptado(d: &ThemeDef, fundo: [u8; 3]) -> Option<ThemeDef> {
    use crate::acessibilidade::contraste;
    if contraste(d.text, fundo) >= 4.5 {
        return None;
    }
    let (claro, escuro) = ([238, 236, 232], [16, 17, 20]);
    let dark = contraste(claro, fundo) >= contraste(escuro, fundo);
    let destaque = legivel(d.accent, [fundo; 2]);
    Some(ThemeDef {
        dark,
        panel: fundo,
        window: fundo,
        field: fundo,
        text: if dark { claro } else { escuro },
        accent: destaque,
        principal: d.principal.map(|p| legivel(p, [fundo; 2])),
        linha: None,
        texto_destaque: None,
        icone_base: None,
        icone_resultado: Some(destaque),
        ..d.clone()
    })
}

/// A cor pedida, puxada só o necessário para ler sobre `fundo` (3:1).
pub fn legivel_sobre(cor: Color32, fundo: [u8; 3]) -> Color32 {
    c(legivel([cor.r(), cor.g(), cor.b()], [fundo; 2]))
}

/// (fundo, barra) do item ativo com um tema dado.
pub fn marca_do_ativo(d: &ThemeDef) -> (Color32, Color32) {
    (c(fundo_marcado(d)), c(cor_da_barra(d)))
}

/// Fundo do item ativo da árvore nos temas que o marcam: cheio, para o nome ler sobre a peça.
fn fundo_marcado(d: &ThemeDef) -> [u8; 3] {
    mixa(d.panel, d.accent, if d.dark { 0.42 } else { 0.18 })
}

/// Barra do item ativo: a cor do botão principal (brasa na Forja, azul na Viva). O fundo, que é a
/// seleção, segue o destaque.
fn cor_da_barra(d: &ThemeDef) -> [u8; 3] {
    d.principal.unwrap_or(d.accent)
}

/// (fundo, barra) do item ativo da árvore, quando o tema em uso o marca.
pub fn item_ativo() -> Option<(Color32, Color32)> {
    current().filter(|d| d.item_marcado).map(|d| (c(fundo_marcado(&d)), c(cor_da_barra(&d))))
}

/// Letra de um título pintado à mão (nome da bancada na aba): a fonte própria nos temas que a usam, a
/// proporcional de sempre nos outros. O desenho dela foi conferido a partir de 14 px.
pub fn fonte_de_titulo(ui: &egui::Ui, tamanho: f32) -> egui::FontId {
    if current().is_some_and(|d| d.fonte == Fonte::Fenkra) {
        egui::FontId::new(tamanho.max(14.), egui::TextStyle::Heading.resolve(ui.style()).family)
    } else {
        egui::FontId::proportional(tamanho)
    }
}

/// Título de painel ou nome de bancada. No tema com `titulo_cota`, na fonte de títulos sobre uma linha
/// de cota; nos outros, o texto de sempre no papel pedido (`Heading` puro, os demais em negrito).
pub fn titulo_de_painel(ui: &mut egui::Ui, texto: &str, papel: egui::TextStyle) -> egui::Response {
    let Some(marca) = current().and_then(|d| d.titulo_cota).map(c) else {
        if papel == egui::TextStyle::Heading {
            return ui.heading(texto);
        }
        return ui.add(egui::Label::new(egui::RichText::new(texto).text_style(papel).strong()).truncate().selectable(false));
    };
    const PONTO: f32 = 5.;
    const RECUO: f32 = 14.;
    let fonte = fonte_de_titulo(ui, papel.resolve(ui.style()).size);
    let tinta = ui.visuals().text_color();
    let largura = ui.available_width();
    let rico = egui::RichText::new(texto).font(fonte).color(tinta);
    let galeria = egui::WidgetText::from(rico).into_galley(ui, Some(egui::TextWrapMode::Truncate), (largura - RECUO - 8.).max(24.), egui::TextStyle::Heading);
    let (r, resp) = ui.allocate_exact_size(egui::vec2(largura.max(RECUO + 8. + galeria.size().x), galeria.size().y + 7.), egui::Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, texto));
    if ui.is_rect_visible(r) {
        let p = ui.painter();
        let y = r.bottom() - 3.;
        let (a, b) = (r.left() + 4., r.right() - 4.);
        p.line_segment([egui::pos2(a, y), egui::pos2(b, y)], Stroke::new(1., marca));
        for x in [a, b] {
            p.line_segment([egui::pos2(x - 3., y + 3.), egui::pos2(x + 3., y - 3.)], Stroke::new(1.5, marca));
        }
        let meio = r.top() + galeria.size().y / 2.;
        p.rect_filled(egui::Rect::from_center_size(egui::pos2(r.left() + 6., meio), egui::Vec2::splat(PONTO)), 0., marca);
        p.galley(egui::pos2(r.left() + RECUO, r.top()), galeria, tinta);
    }
    resp
}

/// Faixas da barra (fundo A, fundo B, destaque) do tema em uso.
pub fn bands() -> Option<(Color32, Color32, Color32)> {
    current().map(|d| (c(d.band_a), c(d.band_b), c(d.accent)))
}

/// Miniatura do tema (para escolher): faixa da barra, painel, destaque e viewport.
pub fn swatch_tam(ui: &mut egui::Ui, def: &ThemeDef, selected: bool, tam: egui::Vec2) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(tam, egui::Sense::click());
    // o nome é anunciado mesmo sendo pintado
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, crate::i18n::tr(&def.name)));
    let k = (tam.y / 76.).min(1.);
    // B321: anel de foco quando o Tab chega aqui
    let resp = crate::teclado::anel(ui, resp);
    let p = ui.painter();
    let hover = resp.hovered();
    p.rect_filled(r, 8., c(def.panel));
    // viewport em degradê
    let vp = egui::Rect::from_min_max(r.min + egui::vec2(34. * k, 18. * k), r.max - egui::vec2(6. * k, 18.));
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(vp.left_top(), c(def.bg_top));
    mesh.colored_vertex(vp.right_top(), c(def.bg_top));
    mesh.colored_vertex(vp.right_bottom(), c(def.bg_bottom));
    mesh.colored_vertex(vp.left_bottom(), c(def.bg_bottom));
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(mesh));
    // barra de comandos e árvore
    p.rect_filled(egui::Rect::from_min_size(r.min + egui::vec2(4., 4.), egui::vec2(r.width() - 8., 10.)), 3., c(def.band_b));
    for i in 0..5 {
        p.rect_filled(egui::Rect::from_min_size(r.min + egui::vec2(8. + i as f32 * 12., 6.), egui::vec2(7., 6.)), 1.5, c(def.accent));
    }
    for i in 0..4 {
        p.rect_filled(egui::Rect::from_min_size(r.min + egui::vec2(6. * k, (22. + i as f32 * 9.) * k), egui::vec2(22. * k, 4. * k)), 1., mix(def.panel, def.text, 0.4));
    }
    // o título em linha de cota aparece também na amostra
    if let Some(m) = def.titulo_cota {
        let y = r.top() + 18.5;
        p.line_segment([egui::pos2(r.left() + 6., y), egui::pos2(r.left() + 28., y)], Stroke::new(1.5, c(m)));
    }
    // peça na viewport
    let cc = vp.center();
    p.circle_filled(cc, 9. * k, c(def.peca.unwrap_or(PECA_PADRAO)));
    p.circle_stroke(cc, 9. * k, Stroke::new(1., c(def.aresta.unwrap_or([20, 22, 26]))));
    let mut job = egui::text::LayoutJob::simple_singleline(crate::i18n::tr(&def.name).to_string(), egui::FontId::proportional(12.), c(def.text));
    job.wrap = egui::text::TextWrapping::truncate_at_width(tam.x - 4.);
    let g = p.layout_job(job);
    p.galley(egui::pos2(r.center().x - g.size().x / 2., r.bottom() - 9. - g.size().y / 2.), g, c(def.text));
    let stroke = if selected { Stroke::new(2.5, c(def.accent)) } else if hover { Stroke::new(1.5, mix(def.panel, def.accent, 0.6)) } else { Stroke::new(1., mix(def.panel, def.text, 0.2)) };
    p.rect_stroke(r, 8., stroke, egui::StrokeKind::Inside);
    // marca além da borda, para a escolha não depender só da cor
    if selected {
        let m = r.right_top() + egui::vec2(-11., 11.);
        p.circle_filled(m, 8., c(def.accent));
        let traco = Stroke::new(2., c(def.panel));
        p.line_segment([m + egui::vec2(-4., 0.), m + egui::vec2(-1., 3.)], traco);
        p.line_segment([m + egui::vec2(-1., 3.), m + egui::vec2(4., -3.)], traco);
    }
    resp
}

fn dark_now() -> bool {
    current().is_none_or(|d| d.dark)
}

/// Cores de estado legíveis no tema em uso (ok, aviso, erro). Com a paleta segura (B321) saem do
/// par azul x laranja, que as três deficiências de cor separam; o símbolo do estado acompanha a cor.
/// Cor calculada numa escala de análise, a partir de paradas do tema.
pub fn cor_da_escala(c: [f32; 3]) -> Color32 {
    let [r, g, b] = c.map(|x| (x.clamp(0., 1.) * 255.) as u8);
    Color32::from_rgb(r, g, b)
}

/// Cor opaca a partir dos três canais guardados no tema.
pub fn cor_rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// A mesma cor do tema com outra opacidade (0 a 255), sem criar cor nova.
pub fn com_alfa(c: Color32, alfa: u8) -> Color32 {
    let [r, g, b, _] = c.to_array();
    Color32::from_rgba_unmultiplied(r, g, b, alfa)
}

pub fn st_ok() -> Color32 {
    estado(Estado::Ok)
}
pub fn st_warn() -> Color32 {
    estado(Estado::Aviso)
}
pub fn st_err() -> Color32 {
    estado(Estado::Erro)
}
fn estado(e: Estado) -> Color32 {
    c(cor_estado(e, dark_now(), paleta_segura()))
}

/// Cores por papel na seleção do comando e na prévia (B246, B247). Ficam longe do azul da peça, do
/// aviso e do erro, para o volume que sai, a ferramenta e o plano neutro nunca se confundirem.
pub fn papel_retirada() -> Color32 {
    c(cor_papel(Papel::Retirada, dark_now(), paleta_segura()))
}
pub fn papel_ferramenta() -> Color32 {
    c(cor_papel(Papel::Ferramenta, dark_now(), paleta_segura()))
}
pub fn papel_neutro() -> Color32 {
    c(cor_papel(Papel::Neutro, dark_now(), paleta_segura()))
}
/// Corpo alvo da booleana, da divisão e do mover (B300).
pub fn papel_alvo() -> Color32 {
    c(cor_papel(Papel::Alvo, dark_now(), paleta_segura()))
}

/// Eixos H e V do sketch (B437): as cores de X e Y, mais claras no fundo escuro; com a paleta
/// segura, laranja e azul, que nenhum tipo comum de daltonismo confunde.
pub fn eixo_sketch(v: bool) -> Color32 {
    let cor = match (v, dark_now(), paleta_segura()) {
        (false, _, true) => [230, 140, 30],
        (true, _, true) => [70, 140, 235],
        (false, true, false) => [235, 95, 95],
        (false, false, false) => [200, 40, 40],
        (true, true, false) => [95, 205, 110],
        (true, false, false) => [30, 140, 50],
    };
    c(cor)
}

/// Cor que vem de um dado da pessoa (uma regra, a aparência de um furo), não do tema.
pub fn cor_do_dado(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tema escuro com fundo branco (ou o contrário): o que se escreve sobre a vista lê em todo tema.
    #[test]
    fn texto_sobre_a_vista_le_em_qualquer_fundo() {
        use crate::acessibilidade::contraste as k;
        for d in all() {
            for fundo in [[255; 3], [0; 3], [128; 3], [35, 32, 30], [230, 236, 240], d.bg_top, d.bg_bottom] {
                let t = adaptado(&d, fundo).unwrap_or_else(|| d.clone());
                assert!(k(t.text, fundo) >= 4.5, "{}: texto sobre {fundo:?}", d.name);
                if t != d {
                    let (base, res) = cores_dos_icones(&t);
                    assert!(k(base, fundo) >= 3. && k(res, fundo) >= 3., "{}: ícone sobre {fundo:?}", d.name);
                }
            }
        }
    }

    fn lum(c: [u8; 3]) -> f64 {
        let f = |v: u8| {
            let s = v as f64 / 255.;
            if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
    }
    fn contraste(a: [u8; 3], b: [u8; 3]) -> f64 {
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn temas_prontos_tem_contraste_e_peca_distinta() {
        let b = builtin();
        assert_eq!(b.len(), 12);
        for t in &b {
            for (nome, fundo) in [("painel", t.panel), ("janela", t.window), ("campo", t.field)] {
                let r = contraste(t.text, fundo);
                assert!(r >= 4.5, "{}: texto sobre {nome} tem contraste {r:.2}", t.name);
            }
            let peca = t.peca.unwrap_or(PECA_PADRAO);
            for (nome, fundo) in [("topo", t.bg_top), ("base", t.bg_bottom)] {
                let r = contraste(peca, fundo);
                assert!(peca != fundo && r >= 1.25, "{}: peça confunde com o fundo ({nome}) {r:.2}", t.name);
            }
        }
    }

    #[test]
    fn texto_auxiliar_le_em_todos_os_temas() {
        for t in builtin() {
            for (nome, fundo) in [("painel", t.panel), ("janela", t.window), ("campo", t.field)] {
                let r = contraste(texto_fraco(&t), fundo);
                assert!(r >= 4.5, "{}: texto auxiliar sobre {nome} tem contraste {r:.2}", t.name);
            }
        }
    }

    #[test]
    fn contraste_minimo_vale_nas_tres_densidades() {
        for base in builtin() {
            for dens in [0.85_f32, 1.0, 1.15] {
                let mut t = base.clone();
                t.densidade = dens;
                for (nome, fundo) in [("painel", t.panel), ("janela", t.window), ("campo", t.field)] {
                    let r = contraste(t.text, fundo);
                    assert!(r >= 4.5, "{} (densidade {dens}): texto sobre {nome} tem contraste {r:.2}", t.name);
                }
            }
        }
    }

    #[test]
    fn prancheta_fria_separa_base_e_resultado_dos_icones() {
        let t = find("Prancheta Fria").expect("tema");
        let base = t.icone_base.expect("base");
        let res = t.icone_resultado.expect("resultado");
        assert!(lum(base) > lum(res) * 1.5, "base perto demais do resultado");
        assert!(contraste(base, t.panel) >= 2.2, "base some no fundo");
    }

    #[test]
    fn icones_tem_contraste_no_painel_em_todo_tema() {
        let antigo: ThemeDef = serde_json::from_str(
            r#"{"name":"Meu","dark":true,"panel":[20,20,20],"window":[30,30,30],"field":[7,8,9],"text":[90,90,90],"accent":[40,40,120],"band_a":[0,0,0],"band_b":[0,0,0],"bg_top":[0,0,0],"bg_bottom":[0,0,0]}"#,
        )
        .unwrap();
        for t in builtin().into_iter().chain([antigo]) {
            let (base, res) = cores_dos_icones(&t);
            for (nome, c) in [("base", base), ("resultado", res)] {
                for f in [t.panel, t.window] {
                    let r = contraste(c, f);
                    assert!(r >= 3.0, "{}: ícone ({nome}) com contraste {r:.2}", t.name);
                }
            }
        }
    }

    #[test]
    fn nomes_sem_marca_e_padrao_existe() {
        let proibidos = ["neotech", "fusion", "titanium", "aerovision", "cybercad"];
        for t in builtin() {
            let n = t.name.to_lowercase();
            assert!(!proibidos.iter().any(|p| n.contains(p)), "{}", t.name);
        }
        assert_eq!(default_def().name, PADRAO);
    }

    #[test]
    fn json_antigo_de_tema_carrega_com_padroes() {
        let j = r#"{"name":"Meu","dark":true,"panel":[1,2,3],"window":[4,5,6],"field":[7,8,9],"text":[250,250,250],"accent":[1,1,1],"band_a":[0,0,0],"band_b":[0,0,0],"bg_top":[0,0,0],"bg_bottom":[0,0,0]}"#;
        let t: ThemeDef = serde_json::from_str(j).unwrap();
        assert_eq!((t.canto, t.contorno, t.sombra, t.fonte), (6, Contorno::Fino, true, Fonte::Padrao));
        assert!((t.densidade - 1.0).abs() < 1e-6 && t.peca.is_none() && t.icone_base.is_none());
    }

    #[test]
    fn trocar_o_tema_muda_a_revisao_e_as_cores_dos_icones() {
        let ctx = egui::Context::default();
        let b = builtin();
        apply(&ctx, &b[0]);
        let (r0, i0) = (theme_rev(), icon_colors());
        apply(&ctx, &b[0]);
        assert_eq!(theme_rev(), r0, "reaplicar o mesmo tema não muda a revisão");
        apply(&ctx, &b[3]);
        assert_ne!(theme_rev(), r0);
        assert_ne!(icon_colors(), i0);
        assert_eq!(ctx.global_style().visuals.widgets.inactive.corner_radius, egui::CornerRadius::same(2));
    }

    #[test]
    fn fontes_dos_temas_cobrem_acentos_e_simbolos_tecnicos() {
        let base = egui::FontDefinitions::empty();
        for f in [Fonte::Prancheta, Fonte::Cianotipia] {
            let fd = fonts_for(f, &base);
            let ctx = egui::Context::default();
            ctx.set_fonts(fd);
            let mut saida = ctx.run_ui(Default::default(), |_| {});
            saida.textures_delta.clear();
            for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace, egui::FontFamily::Name(TITULO.into())] {
                let id = egui::FontId::new(14., fam.clone());
                for ch in "ØØ±°áâãçéêíóõúÁÇÃÕ".chars() {
                    assert!(ctx.fonts_mut(|x| x.has_glyph(&id, ch)), "{f:?} {fam:?} sem {ch}");
                }
            }
        }
    }

    /// B596: os dois temas novos ligam o acabamento; nenhum outro muda.
    fn novos() -> Vec<ThemeDef> {
        ["Forja", "Prancheta Viva"].map(|n| find(n).expect("tema novo existe")).into()
    }

    #[test]
    fn acabamento_novo_so_nos_dois_temas() {
        for t in builtin() {
            let novo = ["Forja", "Prancheta Viva"].contains(&t.name.as_str());
            assert_eq!((t.principal.is_some(), t.titulo_cota.is_some(), t.item_marcado, t.fonte == Fonte::Fenkra), (novo, novo, novo, novo), "{}", t.name);
        }
        assert_eq!(novos().iter().map(|t| t.dark).collect::<Vec<_>>(), [true, false]);
    }

    /// B608: laranja é cota, aviso ou botão; nunca seleção, item ativo nem recurso pronto.
    #[test]
    fn laranja_nunca_seleciona_nos_temas_novos() {
        use crate::estilo::{contraste, e_quente, paleta, Cena};
        for t in novos() {
            let cena = Cena { fundo_alto: t.bg_top, fundo_baixo: t.bg_bottom, peca: t.peca.unwrap(), intensidade: 1. };
            let p = paleta(&t, &cena);
            let (base, resultado) = cores_dos_icones(&t);
            for (nome, cor) in [("destaque", t.accent), ("seleção", p.selecao.cor), ("mouse", p.mouse.cor), ("referência", p.referencia.cor), ("item ativo", fundo_marcado(&t)), ("ícone", base), ("resultado", resultado)] {
                assert!(!e_quente(cor), "{}: {nome} {cor:?} é laranja", t.name);
            }
            assert!(contraste(t.text, fundo_marcado(&t)) >= 4.5, "{}: nome do item ativo não lê", t.name);
            assert!(contraste(cor_da_barra(&t), fundo_marcado(&t)) >= 2., "{}: barra some no item ativo", t.name);
            for f in [t.panel, t.window] {
                assert!(contraste(t.titulo_cota.unwrap(), f) >= 3., "{}: marca do título some", t.name);
            }
            let (fundo, texto) = crate::barra_comando::principal(t.principal.unwrap());
            assert!(contraste(fundo, texto) >= 4.5 && contraste(fundo, t.panel) >= 3., "{}: botão principal", t.name);
        }
    }

    #[test]
    fn fonte_propria_so_no_titulo_e_com_reserva() {
        let base = egui::FontDefinitions::default();
        let fd = fonts_for(Fonte::Fenkra, &base);
        for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            assert_eq!(fd.families[&fam], base.families[&fam], "{fam:?} mudou");
        }
        let titulo = &fd.families[&egui::FontFamily::Name(TITULO.into())];
        assert_eq!(titulo[0], "tema_titulo");
        assert_eq!(titulo[1..], base.families[&egui::FontFamily::Proportional][..]);
        let com_glifos = |fd: egui::FontDefinitions, texto: &str| {
            let ctx = egui::Context::default();
            ctx.set_fonts(fd);
            let mut saida = ctx.run_ui(Default::default(), |_| {});
            saida.textures_delta.clear();
            let id = egui::FontId::new(16., egui::FontFamily::Name(TITULO.into()));
            for ch in texto.chars() {
                assert!(ctx.fonts_mut(|x| x.has_glyph(&id, ch)), "sem {ch}");
            }
        };
        // sozinha, sem reserva, cobre o português e os símbolos técnicos
        let mut so_ela = fd.clone();
        so_ela.families.insert(egui::FontFamily::Name(TITULO.into()), vec!["tema_titulo".into()]);
        com_glifos(so_ela, "ØØ±°áâãàçéêíóõôúÁÂÃÀÇÉÊÍÓÕÔÚ⌀·—");
        // letra grega não existe nela: vem da reserva
        com_glifos(fd, "Ωλ");
    }
}
