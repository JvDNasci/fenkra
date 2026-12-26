// SPDX-License-Identifier: LGPL-2.1-or-later
//! Folha → primitivas (mm, origem no canto inferior esquerdo, y para cima). A tela e as
//! exportações (PDF, SVG, DXF) desenham a mesma lista.

use crate::source::{circle, Models, Proj};
use crate::*;
use fenkra_core::pmi::{dash_pattern, dashed, PmiArrow, PmiBg, PmiFrame, PmiStyle};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    /// aresta visível (0,5)
    Visible,
    /// linha fina: cotas, hachuras, chamadas (0,25)
    Thin,
    /// aresta oculta (tracejada)
    Hidden,
    /// linha de centro / de corte (traço-ponto)
    Center,
    /// moldura e linha de corte (0,7)
    Thick,
}

impl Style {
    pub fn width(self) -> f64 {
        match self {
            Style::Visible => 0.5,
            Style::Thin | Style::Hidden | Style::Center => 0.25,
            Style::Thick => 0.7,
        }
    }
    /// traços (mm) — vazio = contínua
    pub fn dash(self) -> &'static [f64] {
        match self {
            Style::Hidden => &[3., 1.5],
            Style::Center => &[8., 1.5, 1., 1.5],
            _ => &[],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Prim {
    Line { pts: Vec<V2>, style: Style },
    /// polígono cheio (pontas de seta)
    Fill { pts: Vec<V2> },
    /// texto: `pos` é a linha de base no alinhamento dado; ângulo em graus
    Text { pos: V2, text: String, size: f64, angle: f64, align: Align },
}

/// Primitiva e o objeto do desenho a que pertence (para seleção na tela).
#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    pub owner: Option<Id>,
    pub prim: Prim,
    /// cor própria (None = preto)
    pub color: Option<[u8; 3]>,
    /// espessura própria (mm; None = a do tipo de linha)
    pub width: Option<f64>,
    /// texto em negrito
    pub bold: bool,
    /// objeto com problema (âncora quebrada): a tela pinta com a cor de erro do tema
    pub alert: bool,
    /// camada do item, quando o desenho tem camadas (B607)
    pub camada: Option<String>,
}

/// Altura de maiúscula em relação ao corpo da fonte: `size` das primitivas é a altura da maiúscula.
pub const CORPO: f64 = 0.72;

/// Larguras da Helvetica (milésimos do corpo) para os códigos 32 a 126.
const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556,
    1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556,
    333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

fn largura_do_glifo(c: char) -> u16 {
    let c = match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'ê' | 'è' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => return 278,
        'ó' | 'ô' | 'õ' | 'ò' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'Á' | 'À' | 'Â' | 'Ã' => 'A',
        'É' | 'Ê' => 'E',
        'Í' => 'I',
        'Ó' | 'Ô' | 'Õ' => 'O',
        'Ú' => 'U',
        'Ç' => 'C',
        'Ø' => return 778,
        '×' | '±' => return 584,
        '°' => return 400,
        'º' | 'ª' => return 370,
        c => c,
    };
    (c as usize).checked_sub(32).and_then(|i| HELVETICA.get(i)).copied().unwrap_or(833)
}

/// Largura do texto na Helvetica do PDF (mm), com `size` = altura da maiúscula.
pub fn text_width(t: &str, size: f64) -> f64 {
    t.chars().map(|c| largura_do_glifo(c) as f64).sum::<f64>() / 1000. * size / CORPO
}

#[derive(Default)]
struct Out {
    items: Vec<Item>,
    owner: Option<Id>,
    /// cor e espessura das linhas, cor do texto, negrito e ponta das setas do objeto atual
    color: Option<[u8; 3]>,
    width: Option<f64>,
    tcolor: Option<[u8; 3]>,
    bold: bool,
    alert: bool,
    arrow_kind: PmiArrow,
    /// caixa do texto da última nota desenhada com chamada (B370: de onde saem as setas)
    caixa_texto: Option<(V2, V2)>,
}

impl Out {
    /// Começa outro objeto (estilo de volta ao padrão).
    fn reset(&mut self, owner: Option<Id>) {
        self.owner = owner;
        self.color = None;
        self.width = None;
        self.tcolor = None;
        self.bold = false;
        self.alert = false;
        self.arrow_kind = PmiArrow::Padrao;
    }
    /// Cor, espessura (mm), negrito e setas de um estilo de anotação.
    fn style(&mut self, st: &PmiStyle) {
        self.color = st.color;
        self.width = (st.line_width > 0.).then_some(st.line_width as f64);
        self.tcolor = st.text_color.or(st.color);
        self.bold = st.bold;
        self.arrow_kind = st.arrow;
    }
    fn push(&mut self, prim: Prim, text: bool) {
        let color = if text { self.tcolor } else { self.color };
        self.items.push(Item { owner: self.owner, prim, color, width: if text { None } else { self.width }, bold: text && self.bold, alert: self.alert, camada: None });
    }
    fn line(&mut self, pts: Vec<V2>, style: Style) {
        if pts.len() >= 2 {
            self.push(Prim::Line { pts, style }, false);
        }
    }
    fn fill(&mut self, pts: Vec<V2>) {
        if pts.len() >= 3 {
            self.push(Prim::Fill { pts }, false);
        }
    }
    fn seg(&mut self, a: V2, b: V2, style: Style) {
        self.line(vec![a, b], style);
    }
    fn rect(&mut self, lo: V2, hi: V2, style: Style) {
        self.line(vec![lo, [hi[0], lo[1]], hi, [lo[0], hi[1]], lo], style);
    }
    /// Linha com tipo de linha das anotações (0 contínua, 1 tracejada…).
    fn dline(&mut self, pts: Vec<V2>, closed: bool, style: Style, dash: u8) {
        let pat = dash_pattern(dash);
        if pat.is_empty() {
            let mut pts = pts;
            if closed && !pts.is_empty() {
                pts.push(pts[0]);
            }
            self.line(pts, style);
            return;
        }
        let pat: Vec<f64> = pat.iter().map(|x| x * 0.5).collect();
        for piece in dashed(&pts, closed, &pat) {
            self.line(piece, style);
        }
    }
    fn text(&mut self, pos: V2, text: impl Into<String>, size: f64, angle: f64, align: Align) {
        let text = text.into();
        if !text.is_empty() {
            self.push(Prim::Text { pos, text, size, angle, align }, true);
        }
    }
    /// seta com a ponta em `tip` apontando na direção `dir` (tipo de ponta do estilo atual)
    fn arrow(&mut self, tip: V2, dir: V2, size: f64) {
        let l = (dir[0] * dir[0] + dir[1] * dir[1]).sqrt().max(1e-12);
        let d = [dir[0] / l, dir[1] / l];
        let n = [-d[1], d[0]];
        let b = [tip[0] - d[0] * size, tip[1] - d[1] * size];
        let w = size * 0.18;
        match self.arrow_kind {
            PmiArrow::Padrao | PmiArrow::Cheia => self.fill(vec![tip, [b[0] + n[0] * w, b[1] + n[1] * w], [b[0] - n[0] * w, b[1] - n[1] * w]]),
            PmiArrow::Aberta => {
                let w = w * 1.4;
                self.line(vec![[b[0] + n[0] * w, b[1] + n[1] * w], tip, [b[0] - n[0] * w, b[1] - n[1] * w]], Style::Thin)
            }
            PmiArrow::Ponto => self.fill(circle(tip, size * 0.22)),
            PmiArrow::Barra => {
                let k = v2mul(v2unit(v2add(d, n)), size * 0.45);
                self.seg(v2sub(tip, k), v2add(tip, k), Style::Visible)
            }
            PmiArrow::Nenhuma => {}
        }
    }
    /// Gira (graus, anti-horário) e espelha em volta de `c` o que foi desenhado desde `start`.
    fn turn(&mut self, start: usize, c: V2, deg: f64, mirror: bool) {
        if deg.abs() < 1e-9 && !mirror {
            return;
        }
        let (s, co) = deg.to_radians().sin_cos();
        let f = |p: V2| {
            let mut d = v2sub(p, c);
            if mirror {
                d[0] = -d[0];
            }
            [c[0] + d[0] * co - d[1] * s, c[1] + d[0] * s + d[1] * co]
        };
        for it in &mut self.items[start..] {
            match &mut it.prim {
                Prim::Line { pts, .. } | Prim::Fill { pts } => {
                    for p in pts.iter_mut() {
                        *p = f(*p);
                    }
                }
                Prim::Text { pos, angle, align, .. } => {
                    *pos = f(*pos);
                    *angle += deg;
                    if mirror {
                        *align = match align {
                            Align::Left => Align::Right,
                            Align::Right => Align::Left,
                            Align::Center => Align::Center,
                        };
                    }
                }
            }
        }
    }
}

fn v2sub(a: V2, b: V2) -> V2 {
    [a[0] - b[0], a[1] - b[1]]
}
fn v2add(a: V2, b: V2) -> V2 {
    [a[0] + b[0], a[1] + b[1]]
}
fn v2mul(a: V2, k: f64) -> V2 {
    [a[0] * k, a[1] * k]
}
fn v2len(a: V2) -> f64 {
    (a[0] * a[0] + a[1] * a[1]).sqrt()
}
fn v2unit(a: V2) -> V2 {
    let l = v2len(a).max(1e-12);
    [a[0] / l, a[1] / l]
}

/// Ponto da vista (mm do modelo) → folha.
pub fn to_sheet(v: &View, p: &Proj, q: V2) -> V2 {
    let (q, c) = (crate::vistas::mapa(v, q), crate::vistas::mapa(v, p.center));
    [v.pos[0] + (q[0] - c[0]) * v.scale, v.pos[1] + (q[1] - c[1]) * v.scale]
}

/// Folha → ponto da vista (mm do modelo).
pub fn from_sheet(v: &View, p: &Proj, s: V2) -> V2 {
    let c = crate::vistas::mapa(v, p.center);
    crate::vistas::desmapa(v, [c[0] + (s[0] - v.pos[0]) / v.scale, c[1] + (s[1] - v.pos[1]) / v.scale])
}

/// Retângulo da vista na folha.
pub fn view_rect(v: &View, p: &Proj) -> (V2, V2) {
    let a = to_sheet(v, p, p.lo);
    let b = to_sheet(v, p, p.hi);
    ([a[0].min(b[0]) - 2., a[1].min(b[1]) - 2.], [a[0].max(b[0]) + 2., a[1].max(b[1]) + 2.])
}

/// Mantém as vistas projetadas alinhadas com a mãe (x para superior/inferior, y para laterais).
pub fn align_views(d: &mut Drawing) {
    let pos: Vec<(Id, V2)> = d.views.iter().map(|v| (v.id, v.pos)).collect();
    let scale: Vec<(Id, f64)> = d.views.iter().map(|v| (v.id, v.scale)).collect();
    for v in &mut d.views {
        if let ViewKind::Projected { parent, dir } = &v.kind {
            let Some(pp) = pos.iter().find(|x| x.0 == *parent).map(|x| x.1) else { continue };
            match dir {
                Dir::Topo | Dir::Base => v.pos[0] = pp[0],
                Dir::Esquerda | Dir::Direita | Dir::Tras => v.pos[1] = pp[1],
                _ => {}
            }
            if let Some(s) = scale.iter().find(|x| x.0 == *parent) {
                v.scale = s.1;
            }
        }
        if let Some(s) = v.aux.as_ref().and_then(|a| scale.iter().find(|x| x.0 == a.mae)) {
            v.scale = s.1;
        }
        if let ViewKind::Section { parent, .. } = &v.kind {
            if let Some(s) = scale.iter().find(|x| x.0 == *parent) {
                v.scale = s.1;
            }
        }
    }
}

/// Valor de uma cota (mm do modelo ou graus) e os pontos na folha.
pub fn dim_value(dm: &Dim, v: &View, p: &Proj) -> Option<(f64, Vec<V2>)> {
    let ax = p.axes?;
    let anchors = crate::lote::ancoras(dm, p);
    let pts: Vec<V2> = anchors.iter().map(|a| to_sheet(v, p, ax.project(*a))).collect();
    let q: Vec<V2> = anchors.iter().map(|a| ax.project(*a)).collect();
    let val = match dm.kind {
        DimKind::Horizontal if q.len() >= 2 => (q[1][0] - q[0][0]).abs(),
        DimKind::Vertical if q.len() >= 2 => (q[1][1] - q[0][1]).abs(),
        DimKind::Aligned | DimKind::Radius if q.len() >= 2 => v2len(v2sub(q[1], q[0])),
        DimKind::Diameter if q.len() >= 2 => 2. * v2len(v2sub(q[1], q[0])),
        DimKind::Angle if q.len() >= 3 => {
            let (a, b) = (v2sub(q[1], q[0]), v2sub(q[2], q[0]));
            (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1]).abs().to_degrees()
        }
        _ => return None,
    };
    let val = match dm.kind {
        // B149: comprimento de arco = raio (vértice ao primeiro ponto) × ângulo
        DimKind::Angle if dm.opcoes.arco => val.to_radians() * v2len(v2sub(q[1], q[0])),
        DimKind::Horizontal | DimKind::Vertical | DimKind::Aligned if dm.opcoes.meia => 2. * val,
        _ => val,
    };
    Some((val, pts))
}

/// Classe de ajuste com os desvios da ISO 286 ao lado (ou no lugar), quando a cota pede.
fn com_desvios(d: &Drawing, dm: &Dim, val: f64, tol: String) -> String {
    if dm.opcoes.ajuste == 0 || dm.tol_mode != TolMode::Livre || dm.kind == DimKind::Angle {
        return tol;
    }
    let Some((max, min)) = fenkra_tolerancias::ajustes::ClasseTol::parse(tol.trim()).and_then(|c| c.limites_mm(val)) else { return tol };
    let casas = dm.opcoes.precisao_tol.or(Some(3));
    let n = |x: f64| {
        if x.abs() < 5e-4 {
            "0".to_string()
        } else {
            format!("{}{}", if x > 0. { "+" } else { "-" }, d.num_p(x.abs(), casas))
        }
    };
    let desvios = format!("{}/{}", n(max - val), n(min - val));
    if dm.opcoes.ajuste == 1 {
        desvios
    } else {
        format!("{tol} ({desvios})")
    }
}

/// Texto da cota: valor (ou texto próprio, onde "<>" vira o valor) e tolerância.
pub fn dim_text(d: &Drawing, dm: &Dim, val: f64) -> String {
    let n = d.num_p(val, dm.precision);
    let base = match dm.kind {
        DimKind::Radius => format!("R{n}"),
        DimKind::Diameter => format!("Ø{n}"),
        DimKind::Angle if dm.opcoes.arco => format!("⌒{n}"),
        DimKind::Angle => format!("{n}°"),
        _ => n,
    };
    let base = crate::cotas::envolver(&dm.opcoes, dm.kind, base);
    let t = if dm.text.is_empty() { base } else { dm.text.replace("<>", &base) };
    let tol = com_desvios(d, dm, val, dm.tol_text(d));
    if tol.is_empty() {
        t
    } else {
        format!("{t} {tol}")
    }
}

/// Texto preso a uma linha (dobra da planificada): deitado junto dela, do lado de fora do centro da
/// vista e além das linhas paralelas vizinhas. Sem linha por perto, fica ao lado do ponto.
fn rotulo_de_linha(o: &mut Out, v: &View, p: &Proj, q: V2, texto: &str, s: f64) {
    let pe = to_sheet(v, p, q);
    let segmentos: Vec<(V2, V2)> = p.lines.iter().flat_map(|(l, _)| l.windows(2).map(|w| (to_sheet(v, p, w[0]), to_sheet(v, p, w[1])))).collect();
    let dist = |a: V2, b: V2| {
        let ab = v2sub(b, a);
        let t = (dot2(v2sub(pe, a), ab) / dot2(ab, ab).max(1e-12)).clamp(0., 1.);
        v2len(v2sub(pe, v2add(a, v2mul(ab, t))))
    };
    let Some(mut u) = segmentos.iter().filter(|(a, b)| dist(*a, *b) < 0.05 && v2len(v2sub(*b, *a)) > 1.).max_by(|x, y| v2len(v2sub(x.1, x.0)).total_cmp(&v2len(v2sub(y.1, y.0)))).map(|(a, b)| v2unit(v2sub(*b, *a))) else {
        o.text([pe[0] + 1., pe[1] + 1.], texto.to_string(), s, 0., Align::Left);
        return;
    };
    if u[0] < -1e-9 || (u[0].abs() <= 1e-9 && u[1] < 0.) {
        u = v2mul(u, -1.);
    }
    let cima = [-u[1], u[0]];
    let (lo, hi) = view_rect(v, p);
    let para_fora = dot2(v2sub(pe, v2mul(v2add(lo, hi), 0.5)), cima) >= 0.;
    let n = if para_fora { cima } else { v2mul(cima, -1.) };
    // além das paralelas da mesma dobra (linha de centro e limites do arco)
    let longe = segmentos
        .iter()
        .filter(|(a, b)| v2len(v2sub(*b, *a)) > 1. && dot2(v2unit(v2sub(*b, *a)), cima).abs() < 1e-3)
        .map(|(a, _)| dot2(v2sub(*a, pe), n))
        .filter(|d| *d > 0. && *d < 5.)
        .fold(0., f64::max);
    let afasta = longe + 1. + if para_fora { 0. } else { s };
    o.text(v2add(pe, v2mul(n, afasta)), texto.to_string(), s, u[1].atan2(u[0]).to_degrees(), Align::Center);
}

/// Rosca dos furos por cima das arestas da vista.
fn roscas_into(o: &mut Out, v: &View, p: &Proj, m: &mut Models) {
    o.reset(Some(v.id));
    o.color = v.color;
    for (pl, tracejada) in crate::roscas::linhas(m, v, p) {
        o.line(pl, if tracejada { Style::Hidden } else { Style::Thin });
    }
    o.color = None;
}

/// Primitivas de uma vista (linhas, sombreado, hachura, rótulo e marcas de corte/detalhe).
fn view_into(o: &mut Out, d: &Drawing, v: &View, p: &Proj, th: f64, ap: Option<&[crate::camadas::Aparencia]>) {
    o.reset(Some(v.id));
    // sombreado (por baixo das arestas)
    if v.render != Render::Arestas {
        for (t, g) in &p.shade {
            o.color = Some([*g, *g, *g]);
            for t in crate::vistas::recortar_area(v, t) {
                o.fill(t.iter().map(|q| to_sheet(v, p, *q)).collect());
            }
        }
    }
    for (i, (pl, k)) in p.lines.iter().enumerate() {
        let a = ap.and_then(|a| a.get(i)).copied().unwrap_or_default();
        o.color = a.cor.or(v.color);
        let style = match k {
            3 | 7 => Style::Hidden,
            4 | 6 => Style::Thin,
            5 => Style::Center,
            _ => Style::Visible,
        };
        // só sombreado: sem arestas (a borda do detalhe e as linhas de explosão ficam)
        if v.render == Render::Sombreado && *k != 4 && *k != 7 {
            continue;
        }
        o.width = a.espessura.or((style == Style::Visible && v.line_width > 0.).then_some(v.line_width));
        let style = match a.tipo {
            None => style,
            Some(crate::camadas::TipoTraco::Continua) => Style::Visible,
            Some(crate::camadas::TipoTraco::Tracejada) => Style::Hidden,
            Some(crate::camadas::TipoTraco::TracoPonto) => Style::Center,
        };
        for pl in crate::vistas::recortar_linha(v, pl) {
            o.line(pl.iter().map(|q| to_sheet(v, p, *q)).collect(), style);
        }
    }
    o.width = None;
    o.color = None;
    for pl in crate::vistas::linhas_de_ruptura(v, p) {
        o.line(pl.iter().map(|q| to_sheet(v, p, *q)).collect(), Style::Thin);
    }
    for (q, t) in &p.labels {
        rotulo_de_linha(o, v, p, *q, t, th * 0.7);
    }
    // hachura: padrão, ângulo e passo da vista; no corte de montagem cada peça alterna o ângulo
    if !p.hatch.is_empty() {
        let mut grupos = vec![];
        let mut loops: Vec<Vec<V2>> = vec![];
        for (i, lp) in p.hatch.iter().enumerate() {
            for lp in crate::vistas::recortar_area(v, lp) {
                loops.push(lp.iter().map(|q| to_sheet(v, p, *q)).collect());
                grupos.push(p.hatch_group.get(i).copied().unwrap_or(0));
            }
        }
        let ang = v.corte.borda == crate::corte::Borda::Serrilhada;
        for lp in loops.iter().filter(|_| v.locais.is_empty()) {
            if ang {
                // borda serrilhada: traço de ruptura fino em volta da face cortada
                o.line(crate::corte::serrilhar(lp, th.max(2.), (th * 0.3).max(0.8)), Style::Thin);
            } else if p.seams.is_empty() {
                o.line(lp.clone(), Style::Visible);
            } else {
                // corte em degraus: o contorno não passa sobre a junção entre segmentos
                let sx: Vec<f64> = p.seams.iter().map(|x| to_sheet(v, p, [*x, 0.])[0]).collect();
                for i in 0..lp.len() {
                    let (a, b) = (lp[i], lp[(i + 1) % lp.len()]);
                    if (a[0] - b[0]).abs() < 1e-6 && sx.iter().any(|x| (x - a[0]).abs() < 1e-6) {
                        continue;
                    }
                    o.seg(a, b, Style::Visible);
                }
            }
        }
        for (a, b) in view_hatch(v, &loops, &grupos) {
            o.seg(a, b, Style::Thin);
        }
    }
    let (lo, hi) = view_rect(v, p);
    if let Some(e) = &p.error {
        o.text([lo[0], hi[1] + 2.], format!("! {e}"), th * 0.8, 0., Align::Left);
    }
    // B427: projeção em segundo plano; a vista está vazia por enquanto
    if p.calculando {
        o.text(v.pos, "Calculando…".to_string(), th, 0., Align::Center);
    }
    // B393: linhas da malha por enquanto; a projeção exata ainda vai substituí-las
    if p.previa {
        o.text([lo[0], lo[1] - th * 0.9], "prévia".to_string(), th * 0.6, 0., Align::Left);
    }
    if v.label {
        let lbl = match &v.kind {
            ViewKind::Section { label, .. } => format!("CORTE {label}-{label} ({})", scale_text(v.scale)),
            ViewKind::Detail { label, .. } => format!("DETALHE {label} ({})", scale_text(v.scale)),
            _ if v.aux.is_some() => format!("VISTA {} ({})", v.aux.as_ref().map_or("", |a| a.letra.as_str()), scale_text(v.scale)),
            _ => format!("{} ({})", v.name, scale_text(v.scale)),
        };
        o.text([(lo[0] + hi[0]) / 2., lo[1] - th * 1.8], lbl, th, 0., Align::Center);
    }
    // marcas nas vistas mãe: linha de corte e círculo de detalhe
    for c in d.views.iter() {
        if let Some(a) = c.aux.as_ref().filter(|a| a.mae == v.id) {
            o.owner = Some(c.id);
            seta_auxiliar(o, d, v, p, c, a, th);
            o.owner = Some(v.id);
        }
        match &c.kind {
            ViewKind::Section { parent, a, b, label } if *parent == v.id => {
                o.owner = Some(c.id);
                let path: Vec<V2> = crate::corte::caminho(*a, *b, &c.corte.pontos).into_iter().map(|q| to_sheet(v, p, q)).collect();
                for w in path.windows(2) {
                    o.seg(w[0], w[1], Style::Center);
                }
                let n_seg = path.len() - 1;
                // pontas e viradas da linha em traço grosso; a seta de cada ponta olha para o lado visto
                for (i, e) in path.iter().enumerate() {
                    let u_in = (i > 0).then(|| v2unit(v2sub(*e, path[i - 1])));
                    let u_out = (i < n_seg).then(|| v2unit(v2sub(path[i + 1], *e)));
                    if let Some(u) = u_out {
                        o.seg(*e, v2add(*e, v2mul(u, 4.)), Style::Thick);
                    }
                    if let Some(u) = u_in {
                        o.seg(*e, v2add(*e, v2mul(u, -4.)), Style::Thick);
                    }
                    if i != 0 && i != n_seg {
                        continue;
                    }
                    let (u, s) = if i == 0 { (u_out.unwrap(), -1.) } else { (u_in.unwrap(), 1.) };
                    let n = [u[1], -u[0]];
                    let e2 = v2add(*e, v2mul(u, s * 4.));
                    o.seg(*e, e2, Style::Thick);
                    let tail = v2add(e2, v2mul(n, -6.));
                    o.seg(e2, tail, Style::Thin);
                    o.arrow(e2, n, 3.);
                    o.text(v2add(v2add(tail, v2mul(u, s * 2.5)), [0., -th / 2.]), label.clone(), th * 1.2, 0., Align::Center);
                }
                o.owner = Some(v.id);
            }
            ViewKind::Detail { parent, center, radius, label } if *parent == v.id => {
                o.owner = Some(c.id);
                let base: Vec<V2> = if c.detalhe.contorno.len() >= 3 {
                    let mut f = c.detalhe.contorno.clone();
                    f.push(f[0]);
                    f
                } else {
                    circle(*center, *radius)
                };
                let pts = base.into_iter().map(|q| to_sheet(v, p, q)).collect();
                o.line(pts, Style::Thin);
                let at = if c.detalhe.contorno.len() >= 3 {
                    let m = c.detalhe.contorno.iter().fold([f64::MIN; 2], |a, q| [a[0].max(q[0]), a[1].max(q[1])]);
                    to_sheet(v, p, m)
                } else {
                    to_sheet(v, p, [center[0] + radius * 0.75, center[1] + radius * 0.75])
                };
                o.text([at[0] + 1., at[1] + 1.], label.clone(), th * 1.2, 0., Align::Left);
                o.owner = Some(v.id);
            }
            _ => {}
        }
    }
}

/// Seta e letra na vista mãe dizendo de onde a vista auxiliar olha, fora do desenho da vista e sem
/// cruzar cota nem rótulo: a seta corre pela aresta inclinada e se afasta até achar lugar livre.
fn seta_auxiliar(o: &mut Out, d: &Drawing, v: &View, p: &Proj, filha: &View, a: &crate::vistas::Auxiliar, th: f64) {
    let ViewKind::Camera { toward, .. } = filha.kind else { return };
    let Some(ax) = p.axes else { return };
    // o que já está desenhado: os textos da vista e as cotas dela
    let mut cotas = Out::default();
    for dm in d.dims.iter().filter(|x| x.view == v.id) {
        if let Some((val, pts)) = dim_value(dm, v, p) {
            dim_into(&mut cotas, d, dm, v, p, val, &pts);
        }
    }
    let mut segs: Vec<(V2, V2)> = vec![];
    for it in o.items.iter().filter(|it| matches!(it.prim, Prim::Text { .. })).chain(&cotas.items) {
        let pts = crate::geometria::pontos(it);
        segs.extend(pts.windows(2).map(|w| (w[0], w[1])));
        if !matches!(it.prim, Prim::Line { .. }) && pts.len() > 2 {
            segs.push((pts[pts.len() - 1], pts[0]));
        }
    }
    // lado de quem olha, no plano da mãe
    let n = v2unit(ax.project(toward));
    let (lo, hi) = view_rect(v, p);
    let lado = |t: f64| {
        let meio = to_sheet(v, p, [a.a[0] + (a.b[0] - a.a[0]) * t, a.a[1] + (a.b[1] - a.a[1]) * t]);
        // distância até sair da caixa da vista
        let sai = (0..2).filter(|k| n[*k].abs() > 1e-9).map(|k| ((if n[k] > 0. { hi[k] } else { lo[k] }) - meio[k]) / n[k]).fold(f64::MAX, f64::min);
        v2add(meio, v2mul(n, if sai == f64::MAX { 2. } else { sai.max(0.) + 2. }))
    };
    let livre = |ponta: V2| {
        let cauda = v2add(ponta, v2mul(n, 9.));
        let letra = v2add(cauda, v2mul(n, th));
        let r = th * 0.6 + 1.;
        let caixa = [[letra[0] - r, letra[1] - r], [letra[0] + r, letra[1] - r], [letra[0] + r, letra[1] + r], [letra[0] - r, letra[1] + r]];
        !segs.iter().any(|s| {
            distancia_entre(*s, (ponta, cauda)) < 1.5
                || (0..4).any(|k| distancia_entre(*s, (caixa[k], caixa[(k + 1) % 4])) < 1e-9)
                || (0..2).all(|k| (s.0[k] - letra[k]).abs() < r)
        })
    };
    let ponta = (0..40)
        .flat_map(|i| [0.5, 0.35, 0.65, 0.2, 0.8, 0.05, 0.95].map(|t| v2add(lado(t), v2mul(n, i as f64 * 2.))))
        .find(|q| livre(*q))
        .unwrap_or_else(|| lado(0.5));
    let cauda = v2add(ponta, v2mul(n, 9.));
    o.seg(cauda, ponta, Style::Thin);
    o.arrow(ponta, v2mul(n, -1.), 3.);
    let letra = v2add(cauda, v2mul(n, th));
    o.text([letra[0], letra[1] - th / 2.], a.letra.clone(), th * 1.2, 0., Align::Center);
}

/// Distância entre dois segmentos (0 quando se cruzam).
pub(crate) fn distancia_entre(a: (V2, V2), b: (V2, V2)) -> f64 {
    let lado = |p: V2, q: V2, r: V2| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    if lado(a.0, a.1, b.0) * lado(a.0, a.1, b.1) < 0. && lado(b.0, b.1, a.0) * lado(b.0, b.1, a.1) < 0. {
        return 0.;
    }
    let ponto = |q: V2, s: (V2, V2)| {
        let u = [s.1[0] - s.0[0], s.1[1] - s.0[1]];
        let t = (((q[0] - s.0[0]) * u[0] + (q[1] - s.0[1]) * u[1]) / (u[0] * u[0] + u[1] * u[1]).max(1e-12)).clamp(0., 1.);
        (q[0] - s.0[0] - u[0] * t).hypot(q[1] - s.0[1] - u[1] * t)
    };
    ponto(a.0, b).min(ponto(a.1, b)).min(ponto(b.0, a)).min(ponto(b.1, a))
}

/// Primitivas de uma vista só (prévia/fantasma), sem moldura nem o resto da folha.
pub fn view_items(d: &Drawing, id: Id, m: &mut Models) -> Vec<Item> {
    let Some(v) = d.view(id) else { return vec![] };
    let p = m.proj(d, id);
    let mut o = Out::default();
    let ap = crate::camadas_desenho::aparencia_das_linhas(d, v, &p, m);
    view_into(&mut o, d, v, &p, d.text_height, ap.as_deref());
    roscas_into(&mut o, v, &p, m);
    crate::camadas_desenho::aplicar(d, &mut o.items);
    // depois das camadas: a espessura delas vale mais que a do conjunto (B599)
    d.conjunto_linhas.aplicar(&mut o.items);
    o.items
}

/// Primitivas de uma cota já medida (`val` e `pts` vêm de `dim_value`).
fn dim_into(o: &mut Out, d: &Drawing, dm: &Dim, v: &View, p: &Proj, val: f64, pts: &[V2]) {
    let th = d.text_height;
    o.reset(Some(dm.id));
    o.alert = !dm.loose && !dim_anchors_ok(dm, p).iter().all(|b| *b);
    let st = dm.style.over(&v.ann);
    o.style(&st);
    let th = if st.size > 0. { st.size as f64 } else { th };
    let text = format!("{}{}{}", st.prefix, dim_text(d, dm, val), st.suffix);
    let antes = o.items.len();
    dimension(o, dm, pts, &text, th);
    if dm.opcoes.inspecao {
        inspecao(o, antes, th);
    }
}

/// Linhas e cotas de um esboço (B352), com `f` levando o plano do esboço à folha.
fn esboco_into(o: &mut Out, d: &Drawing, e: &crate::esboco::EsbocoDesenho, f: &dyn Fn(V2) -> V2, th: f64) {
    use crate::esboco::TipoLinha;
    for (pts, t) in crate::esboco::tracos(e) {
        let estilo = match t {
            TipoLinha::Visivel => Style::Visible,
            TipoLinha::Fina => Style::Thin,
            TipoLinha::Oculta => Style::Hidden,
            TipoLinha::Centro => Style::Center,
        };
        o.line(pts.into_iter().map(f).collect(), estilo);
    }
    if !e.cotas {
        return;
    }
    for c in crate::esboco::cotas(e) {
        let dm = Dim {
            id: e.id,
            view: e.id,
            kind: c.tipo,
            anchors: vec![],
            offset: 8. * c.lado,
            text: String::new(),
            tol: String::new(),
            style: Default::default(),
            text_pos: None,
            arrows: 0,
            loose: true,
            precision: None,
            tol_mode: Default::default(),
            tol_a: 0.,
            tol_b: 0.,
            opcoes: Default::default(),
            pmi: None,
            alvos: vec![],
            furo: None,
        };
        let mut texto = match c.tipo {
            DimKind::Radius => format!("R{}", d.num(c.valor)),
            DimKind::Diameter => format!("Ø{}", d.num(c.valor)),
            _ => d.num(c.valor),
        };
        if c.referencia {
            texto = format!("({texto})");
        }
        dimension(o, &dm, &[f(c.pts[0]), f(c.pts[1])], &texto, th);
    }
}

/// Primitivas de uma cota avulsa (prévia/fantasma): vazio se não der para medir.
pub fn dim_items(d: &Drawing, dm: &Dim, m: &mut Models) -> Vec<Item> {
    let Some(v) = d.view(dm.view) else { return vec![] };
    let p = m.proj(d, v.id);
    let atual = crate::pontos::viva(dm, &v.source, m).0;
        let dm: &Dim = &atual;
    let Some((val, pts)) = dim_value(dm, v, &p) else { return vec![] };
    let mut o = Out::default();
    dim_into(&mut o, d, dm, v, &p, val, &pts);
    o.items
}

/// Largura de cada coluna e da tabela (a tabela nunca é mais estreita que o título).
fn tabela_larguras(title: &str, headers: &[String], rows: &[Vec<String>], s: f64) -> (Vec<f64>, f64) {
    let ncol = headers.len().max(rows.iter().map(|r| r.len()).max().unwrap_or(0));
    let mut w = vec![0f64; ncol];
    for r in std::iter::once(headers).chain(rows.iter().map(|r| r.as_slice())) {
        for (i, c) in r.iter().enumerate() {
            w[i] = w[i].max(text_width(c, s) + 3.);
        }
    }
    let total: f64 = w.iter().sum::<f64>().max(text_width(title, s) + 4.);
    let k = total / w.iter().sum::<f64>().max(1e-9);
    for x in &mut w {
        *x *= k;
    }
    (w, total)
}

/// Espaço entre blocos de uma tabela dividida (mm).
const VAO_BLOCOS: f64 = 4.;

/// Tabela configurada (B295): colunas já escolhidas, linhas divididas em blocos lado a lado e a
/// linha em destaque (clique numa etiqueta de furo) com contorno de alerta.
fn tabela_cfg(o: &mut Out, pos: V2, title: &str, fin: &crate::tabela::TabelaFinal, cfg: &crate::tabela::ConfigTabela, s: f64, faixa: std::ops::Range<usize>) -> V2 {
    let n = if cfg.dividir == 0 { fin.data.rows.len().max(1) } else { cfg.dividir };
    let total = crate::tabela::n_blocos(fin.data.rows.len(), cfg.dividir);
    let mut x = pos[0];
    let mut altura = 0f64;
    let rh = s * 1.9;
    for (b, bloco) in crate::tabela::blocos(&fin.data.rows, cfg.dividir).into_iter().enumerate() {
        if !faixa.contains(&b) {
            continue;
        }
        let titulo = if cfg.em_folhas && total > 1 { format!("{title} ({}/{total})", b + 1) } else { title.to_string() };
        let tam = table(o, [x, pos[1]], &titulo, &fin.data.headers, bloco, s);
        // linha em destaque dentro deste bloco
        if let Some(k) = cfg.linha_sel.and_then(|r| fin.origem.iter().position(|o| *o == r)) {
            if k / n == b && !fin.data.headers.is_empty() {
                let i = k % n;
                let y1 = pos[1] - rh * (i + 2) as f64;
                let al = o.alert;
                o.alert = true;
                o.rect([x, y1 - rh], [x + tam[0], y1], Style::Visible);
                o.alert = al;
            }
        }
        x += tam[0] + VAO_BLOCOS;
        altura = altura.max(tam[1]);
    }
    [(x - VAO_BLOCOS - pos[0]).max(0.), altura]
}

/// Nome da coluna cujo cabeçalho está debaixo do ponto `q` da folha (para ordenar pelo clique).
pub fn cabecalho_em(pos: V2, title: &str, fin: &crate::tabela::TabelaFinal, cfg: &crate::tabela::ConfigTabela, s: f64, q: V2, faixa: std::ops::Range<usize>) -> Option<String> {
    let rh = s * 1.9;
    // o cabeçalho é a segunda faixa (a primeira é o título)
    if q[1] > pos[1] - rh || q[1] < pos[1] - 2. * rh {
        return None;
    }
    let mut x = pos[0];
    for (b, bloco) in crate::tabela::blocos(&fin.data.rows, cfg.dividir).into_iter().enumerate() {
        if !faixa.contains(&b) {
            continue;
        }
        let (w, total) = tabela_larguras(title, &fin.data.headers, bloco, s);
        if q[0] >= x && q[0] <= x + total {
            let mut cx = x;
            for (i, cw) in w.iter().enumerate() {
                if q[0] <= cx + cw {
                    return fin.data.headers.get(i).cloned();
                }
                cx += cw;
            }
        }
        x += total + VAO_BLOCOS;
    }
    None
}

/// Caixa (canto inferior esquerdo, canto superior direito) que a tabela ocupa na folha onde mora,
/// com `pos` como canto superior esquerdo. `None` se a tabela está vazia ou não desenha nesta folha.
pub fn tabela_caixa(m: &mut Models, d: &Drawing, t: &crate::Table, pos: V2) -> Option<(V2, V2)> {
    tabela_caixa_na(m, d, t, t.sheet, pos)
}

/// Como `tabela_caixa`, numa folha qualquer (a tabela dividida em folhas continua nas seguintes).
pub fn tabela_caixa_na(m: &mut Models, d: &Drawing, t: &crate::Table, folha: Id, pos: V2) -> Option<(V2, V2)> {
    let fin = crate::tabela::dados(m, t, d);
    let total = crate::tabela::n_blocos(fin.data.rows.len(), t.cfg.dividir);
    let faixa = crate::tabela::blocos_na_folha(d, t, folha, total)?;
    let mut o = Out::default();
    o.reset(Some(t.id));
    let [w, h] = tabela_cfg(&mut o, pos, t.kind.label(), &fin, &t.cfg, d.text_height * 0.8, faixa);
    (w > 0. && h > 0.).then_some(([pos[0], pos[1] - h], [pos[0] + w, pos[1]]))
}

/// Primitivas de uma tabela avulsa (prévia/fantasma).
pub fn table_items(pos: V2, title: &str, data: &crate::source::TableData, th: f64) -> Vec<Item> {
    let mut o = Out::default();
    o.reset(None);
    table(&mut o, pos, title, &data.headers, &data.rows, th * 0.8);
    o.items
}

/// Primitivas de uma nota ou símbolo avulso (prévia/fantasma). A ponta presa à vista segue o
/// ponto do modelo, como na folha.
pub fn note_items(d: &Drawing, n: &Note, m: &mut Models) -> Vec<Item> {
    note_out(d, n, m).items
}

/// Caixa do texto da nota (a de onde saem as setas), na folha. `None` sem chamada.
pub fn caixa_da_nota(d: &Drawing, n: &Note, m: &mut Models) -> Option<(V2, V2)> {
    note_out(d, n, m).caixa_texto
}

fn note_out(d: &Drawing, n: &Note, m: &mut Models) -> Out {
    let mut o = Out::default();
    o.reset(Some(n.id));
    let mut n2 = n.clone();
    let view = n.view.and_then(|id| d.view(id));
    crate::setas_nota::acompanhar_modelo(d, &mut n2, m);
    n2.style = view.map(|v| n.style.over(&v.ann)).unwrap_or_else(|| n.style.clone());
    o.style(&n2.style);
    note(&mut o, &n2);
    o
}

/// Linhas de uma marca de centro na folha (quebrada = avisa em vermelho como as cotas).
fn centro_into(o: &mut Out, mc: &crate::centros::MarcaCentro, v: &View, p: &Proj) {
    let t = crate::centros::tracos(mc, p, v.scale);
    o.alert = t.quebrada;
    for (a, b) in &t.segs {
        let (a, b) = (to_sheet(v, p, *a), to_sheet(v, p, *b));
        // do centro da cruz para fora: o traço começa no meio, como a linha de centro
        let mid = [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.];
        o.seg(mid, a, Style::Center);
        o.seg(mid, b, Style::Center);
    }
    for (c, r) in &t.circulos {
        o.line(circle(to_sheet(v, p, *c), r * v.scale), Style::Center);
    }
}

/// Primitivas de uma marca de centro avulsa (prévia/fantasma).
pub fn centro_items(d: &Drawing, mc: &crate::centros::MarcaCentro, m: &mut Models) -> Vec<Item> {
    let Some(v) = d.view(mc.view) else { return vec![] };
    let p = m.proj(d, v.id);
    let mut o = Out::default();
    o.reset(Some(mc.id));
    centro_into(&mut o, mc, v, &p);
    o.items
}

/// Todas as primitivas da folha.
pub fn sheet(d: &Drawing, sheet: Id, m: &mut Models) -> Vec<Item> {
    let _memoria = fenkra_solidos::lembrar_estrutura();
    let mut o = Out::default();
    let Some(sh) = d.sheet(sheet) else { return vec![] };
    let fields = sheet_fields(d, sh, m);
    frame(&mut o, d, sh, &fields, m.dir.as_deref());
    let th = d.text_height;
    let views: Vec<&View> = d.views.iter().filter(|v| v.sheet == sheet).collect();
    for v in &views {
        let p = m.proj(d, v.id);
        let ap = crate::camadas_desenho::aparencia_das_linhas(d, v, &p, m);
        view_into(&mut o, d, v, &p, th, ap.as_deref());
        roscas_into(&mut o, v, &p, m);
    }
    // cotas
    for dm in &d.dims {
        let Some(v) = d.view(dm.view).filter(|v| v.sheet == sheet) else { continue };
        let p = m.proj(d, v.id);
        let atual = crate::pontos::viva(dm, &v.source, m).0;
        let dm: &Dim = &atual;
        let Some((val, pts)) = dim_value(dm, v, &p) else { continue };
        dim_into(&mut o, d, dm, v, &p, val, &pts);
    }
    // esboços (B352): na vista seguem a posição e a escala dela; na folha, mm da folha
    for e in &d.esbocos {
        if crate::esboco::folha(d, e) != Some(sheet) {
            continue;
        }
        let Some(f) = crate::esboco::na_folha(d, e, m) else { continue };
        o.reset(Some(e.id));
        esboco_into(&mut o, d, e, &*f, th);
    }
    // marcas de centro (B294): projetadas de novo na vista a cada desenho
    for mc in &d.centers {
        let Some(v) = d.view(mc.view).filter(|v| v.sheet == sheet) else { continue };
        if !mc.visivel || d.centros_ocultos.contains(&v.id) {
            continue;
        }
        let p = m.proj(d, v.id);
        o.reset(Some(mc.id));
        centro_into(&mut o, mc, v, &p);
    }
    // notas e símbolos
    for n in d.notes.iter().filter(|n| n.sheet == sheet) {
        o.reset(Some(n.id));
        // notas também aceitam campos automáticos ({codigo}, {material}…)
        let mut n2 = n.clone();
        n2.text = crate::resolve(&n.text, &fields);
        // presa à vista: a ponta da chamada segue o ponto do modelo
        let view = n.view.and_then(|id| d.view(id));
        crate::setas_nota::acompanhar_modelo(d, &mut n2, m);
        if let (Some(v), true, Some(a3)) = (view, n.snapped, n.anchor3) {
            let p = m.proj(d, v.id);
            o.alert = !p.error.is_some() && !point_on_geometry(&p, a3);
        }
        n2.style = view.map(|v| n.style.over(&v.ann)).unwrap_or_else(|| n.style.clone());
        o.style(&n2.style);
        note(&mut o, &n2);
    }
    // tabelas (com `em_folhas`, os blocos seguintes caem nas folhas seguintes)
    for t in &d.tables {
        if t.sheet != sheet && !t.cfg.em_folhas {
            continue;
        }
        let fin = crate::tabela::dados(m, t, d);
        let total = crate::tabela::n_blocos(fin.data.rows.len(), t.cfg.dividir);
        if let Some(faixa) = crate::tabela::blocos_na_folha(d, t, sheet, total) {
            o.reset(Some(t.id));
            tabela_cfg(&mut o, t.pos, t.kind.label(), &fin, &t.cfg, th * 0.8, faixa);
        }
        // etiquetas dos furos nas vistas (A1, A2…), com chamada até o furo
        if t.cfg.etiquetas {
            o.reset(None);
            for e in crate::tabela::etiquetas(m, d, t, &fin) {
                if d.view(e.view).is_none_or(|v| v.sheet != sheet) {
                    continue;
                }
                o.alert = t.cfg.linha_sel == Some(e.linha);
                o.seg(e.furo, [e.pos[0] - 0.3, e.pos[1] + 0.3], Style::Thin);
                o.text(e.pos, e.texto.clone(), th * 0.8, 0., Align::Left);
            }
            o.alert = false;
        }
    }
    nuvens_into(&mut o, d, sheet);
    // B117: balão numerado junto de cada característica do plano de inspeção
    if d.inspecao.baloes {
        let caixas = owner_boxes(&o.items);
        for c in crate::inspecao::caracteristicas(d, m).into_iter().filter(|c| c.folha == sheet) {
            let r = th * 0.75;
            // logo depois do texto da característica (na direção dele); sem texto, no canto da caixa
            let texto = o.items.iter().filter(|it| it.owner == Some(c.dono)).find_map(|it| match &it.prim {
                Prim::Text { pos, text, size, angle, align } => Some((*pos, text_width(text, *size), *size, *angle, *align)),
                _ => None,
            });
            let texto = texto.filter(|_| c.tipo == crate::inspecao::TipoCarac::Dimensao);
            let folga = if c.cem_por_cento { th * 0.6 } else { 0. };
            let centro = match (texto, caixas.iter().find(|b| b.0 == c.dono)) {
                (Some((pos, w, size, angle, align)), _) => {
                    let (s, co) = angle.to_radians().sin_cos();
                    let ini = match align {
                        Align::Left => 0.,
                        Align::Center => -w / 2.,
                        Align::Right => -w,
                    };
                    let ao_longo = ini + w + folga + r * 1.4;
                    [pos[0] + co * ao_longo - s * size * 0.4, pos[1] + s * ao_longo + co * size * 0.4]
                }
                (None, Some((_, _, hi))) => [hi[0] + r * 1.2, hi[1] + r * 0.6],
                (None, None) => [c.pos[0] + r * 2., c.pos[1] + r * 2.],
            };
            o.reset(Some(c.dono));
            let pts: Vec<V2> = (0..=32).map(|i| i as f64 / 32. * std::f64::consts::TAU).map(|a| [centro[0] + r * a.cos(), centro[1] + r * a.sin()]).collect();
            o.line(pts, Style::Thin);
            o.text([centro[0], centro[1] - th * 0.35], c.numero.to_string(), th * 0.7, 0., Align::Center);
        }
    }
    crate::camadas_desenho::aplicar(d, &mut o.items);
    // depois das camadas: a espessura delas vale mais que a do conjunto (B599)
    d.conjunto_linhas.aplicar(&mut o.items);
    crate::marca_dagua::aplicar(d, sh.size(), m.dir.as_deref(), &mut o.items);
    o.items
}

/// Nuvens de revisão com o triângulo da letra no canto de cima à esquerda.
fn nuvens_into(o: &mut Out, d: &Drawing, folha: Id) {
    let corrente = crate::nuvem::letra_corrente(d);
    for n in d.nuvens.iter().filter(|n| n.sheet == folha && (!d.nuvens_so_correntes || corrente.as_ref() == Some(&n.rev))) {
        o.reset(Some(n.id));
        o.line(crate::nuvem::contorno(n.de, n.ate), Style::Thin);
        let c = [n.de[0], n.ate[1]];
        o.line(vec![[c[0] - 4.5, c[1] - 2.], [c[0] + 4.5, c[1] - 2.], [c[0], c[1] + 6.], [c[0] - 4.5, c[1] - 2.]], Style::Thin);
        o.text([c[0], c[1] - 0.8], n.rev.clone(), 2.5, 0., Align::Center);
    }
}

/// A folha como vai para o papel e para os arquivos: sem as camadas marcadas para não imprimir.
pub fn sheet_impressa(d: &Drawing, id: Id, m: &mut Models) -> Vec<Item> {
    let mut itens = sheet(d, id, m);
    crate::camadas_desenho::so_o_que_imprime(d, &mut itens);
    itens
}

/// Valores dos campos automáticos da folha (propriedades da origem da primeira vista).
pub fn sheet_fields(d: &Drawing, sh: &Sheet, m: &mut Models) -> std::collections::HashMap<String, String> {
    let mut f = std::collections::HashMap::new();
    let first = d.views.iter().find(|v| v.sheet == sh.id).or(d.views.first());
    let idx = d.sheets.iter().position(|s| s.id == sh.id).unwrap_or(0) + 1;
    let (pn, desc, mat) = first.and_then(|v| m.props(&v.source)).unwrap_or_default();
    let vol = first.map(|v| m.volume(&v.source)).unwrap_or(0.);
    f.insert("codigo".into(), pn);
    f.insert("descricao".into(), if desc.is_empty() { d.name.clone() } else { desc });
    f.insert("material".into(), mat.clone());
    f.insert("volume".into(), if vol > 0. { d.num(vol / 1000.) } else { String::new() });
    // B92: a massa vem da densidade do material da peça (tabela de materiais); a densidade do carimbo
    // só vale quando o material não está na tabela
    let dens = fenkra_core::materiais::material(&mat).map_or(d.title.density, |m| m.densidade);
    f.insert("massa".into(), if vol > 0. { format!("{} kg", d.num(vol / 1000. * dens / 1000.)) } else { String::new() });
    f.insert("escala".into(), first.map(|v| scale_text(v.scale)).unwrap_or_else(|| "1:1".into()));
    f.insert("folha".into(), idx.to_string());
    f.insert("folhas".into(), d.sheets.len().to_string());
    f.insert("formato".into(), sh.format.label().to_string());
    f.insert("data".into(), crate::today());
    f.insert("autor".into(), std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default());
    f.insert("arquivo".into(), first.map(|v| v.source.path.rsplit(['/', '\\']).next().unwrap_or("").to_string()).unwrap_or_default());
    f.insert("revisao".into(), d.revisoes.last().map_or_else(|| d.title.revision.clone(), |r| r.rev.clone()));
    f.insert("data_revisao".into(), d.revisoes.last().map(|r| r.data.clone()).unwrap_or_default());
    f.insert("titulo".into(), d.name.clone());
    // B512: legenda do desenho como campos (o bloco de título montado pelo usuário os usa)
    let t = &d.title;
    let base = f.clone();
    let r = |s: &str| crate::resolve(s, &base);
    f.insert("empresa".into(), r(&t.company));
    f.insert("desenhista".into(), r(&t.drawn_by));
    f.insert("verificado".into(), r(&t.checked_by));
    f.insert("aprovado".into(), r(&t.approved_by));
    f.insert("observacoes".into(), r(&t.notes));
    // nome e propriedades personalizadas da peça ({cliente}…); as do desenho completam as que faltam
    let (nome, pers) = first.map(|v| m.nome_e_personalizadas(&v.source)).unwrap_or_default();
    f.insert("nome".into(), if nome.is_empty() { d.name.clone() } else { nome });
    for (k, v) in pers.iter().chain(d.propriedades.iter()) {
        let k = chave_de_campo(k);
        if !k.is_empty() && !f.contains_key(&k) {
            f.insert(k, v.clone());
        }
    }
    f
}

/// Chave `{x}` de uma propriedade personalizada: minúsculas, espaços viram `_` (B512).
pub fn chave_de_campo(nome: &str) -> String {
    nome.trim().to_lowercase().split_whitespace().collect::<Vec<_>>().join("_").replace(['{', '}'], "")
}

/// Célula da legenda: posição (mm a partir do canto inferior esquerdo da legenda), tamanho,
/// rótulo e valor (texto com campos automáticos).
struct Cell<'a> {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    label: &'a str,
    value: String,
    size: f64,
}

fn frame(o: &mut Out, d: &Drawing, sh: &Sheet, fields: &std::collections::HashMap<String, String>, dir: Option<&std::path::Path>) {
    let [w, h] = sh.size();
    o.rect([0., 0.], [w, h], Style::Thin);
    // margem de arquivamento à esquerda (ISO 5457); o modelo de folha (B512) pode mudar as quatro
    let modelo = d.modelo_da_folha(sh);
    // folha importada inteira (B602): ela já traz moldura, marcas e zoneamento
    if let Some(a) = modelo.and_then(|m| m.arte.as_ref()).filter(|a| a.inteira) {
        arte_importada(o, a, [0., 0.], fields);
        return;
    }
    let mg = modelo.map(|m| m.margens).unwrap_or_default();
    let (l, rr, top, bot) = (mg.esquerda, mg.direita, mg.cima, mg.baixo);
    o.rect([l, bot], [w - rr, h - top], Style::Thick);
    // marcas de centro
    for (a, b) in [([w / 2., 0.], [w / 2., bot]), ([w / 2., h - top], [w / 2., h]), ([0., h / 2.], [l, h / 2.]), ([w - rr, h / 2.], [w, h / 2.])] {
        o.seg(a, b, Style::Thick);
    }
    // zoneamento: números na horizontal, letras na vertical (de cima para baixo), ~50 mm cada
    if sh.zones {
        let (iw, ih) = (w - l - rr, h - top - bot);
        let nx = ((iw / 50.).round() as usize).max(2);
        let ny = ((ih / 50.).round() as usize).max(2);
        for i in 0..=nx {
            let x = l + iw * i as f64 / nx as f64;
            if i > 0 && i < nx {
                o.seg([x, bot - 4.], [x, bot], Style::Thin);
                o.seg([x, h - top], [x, h - top + 4.], Style::Thin);
            }
            if i < nx {
                let mut xc = l + iw * (i as f64 + 0.5) / nx as f64;
                // a marca de centro não passa por cima do número
                if (xc - w / 2.).abs() < 2. {
                    xc = w / 2. + 3.;
                }
                o.text([xc, bot - 3.6], (i + 1).to_string(), 2.5, 0., Align::Center);
                o.text([xc, h - top + 1.2], (i + 1).to_string(), 2.5, 0., Align::Center);
            }
        }
        let letters = "ABCDEFGHJKLMNPQRSTUVWXYZ";
        for j in 0..=ny {
            let y = bot + ih * j as f64 / ny as f64;
            if j > 0 && j < ny {
                o.seg([l - 4., y], [l, y], Style::Thin);
                o.seg([w - rr, y], [w - rr + 4., y], Style::Thin);
            }
            if j < ny {
                let mut yc = h - top - ih * (j as f64 + 0.5) / ny as f64 - 1.2;
                if (yc + 1.25 - h / 2.).abs() < 2.5 {
                    yc = h / 2. + 1.;
                }
                let c = letters.chars().nth(j % letters.len()).unwrap().to_string();
                o.text([l - 2., yc], c.clone(), 2.5, 0., Align::Center);
                o.text([w - rr + 2., yc], c, 2.5, 0., Align::Center);
            }
        }
        // linha de corte das zonas a 4 mm da moldura
        o.rect([l - 4., bot - 4.], [w - rr + 4., h - top + 4.], Style::Thin);
    }
    if let Some(m) = modelo {
        match &m.arte {
            Some(a) => arte_importada(o, a, m.origem_da_arte([w, h]), fields),
            None => bloco_do_modelo(o, d, m, [w, h], fields, dir),
        }
        return;
    }
    let r = 10.;
    let t = &d.title;
    let v = |s: &str| crate::resolve(s, fields);
    let get = |k: &str| fields.get(k).cloned().unwrap_or_default();
    let c = |x: f64, y: f64, w: f64, h: f64, label: &'static str, value: String| Cell { x, y, w, h, label, value, size: 3.0 };
    let (bw, cells, diedro): (f64, Vec<Cell>, Option<(f64, f64, f64)>) = match t.style {
        TitleStyle::Iso7200 => (
            180.,
            vec![
                Cell { size: 4.2, ..c(0., 27., 70., 9., "", v(&t.company)) },
                Cell { size: 4.2, ..c(70., 27., 110., 9., "TÍTULO", v(&t.title)) },
                c(0., 18., 60., 9., "CÓDIGO", v(&t.pn)),
                c(60., 18., 60., 9., "MATERIAL", v(&t.material)),
                c(120., 18., 30., 9., "ESCALA", get("escala")),
                c(150., 18., 30., 9., "FORMATO", get("formato")),
                c(0., 9., 60., 9., "DESENHO", v(&t.drawn_by)),
                c(60., 9., 30., 9., "VERIFICADO", v(&t.checked_by)),
                c(90., 9., 30., 9., "DATA", v(&t.date)),
                c(120., 9., 30., 9., "REVISÃO", v(&t.revision)),
                c(150., 9., 30., 9., "FOLHA", format!("{}/{}", get("folha"), get("folhas"))),
                c(0., 0., 130., 9., "OBSERVAÇÕES", v(&t.notes)),
                c(130., 0., 50., 9., "MASSA", get("massa")),
            ],
            None,
        ),
        TitleStyle::Abnt => (
            175.,
            vec![
                Cell { size: 4.2, ..c(0., 36., 70., 14., "", v(&t.company)) },
                Cell { size: 4.0, ..c(70., 36., 105., 14., "TÍTULO", v(&t.title)) },
                c(0., 27., 70., 9., "DESENHO Nº", v(&t.pn)),
                c(70., 27., 65., 9., "MATERIAL", v(&t.material)),
                c(135., 27., 20., 9., "ESCALA", get("escala")),
                c(155., 27., 20., 9., "UNIDADE", "mm".into()),
                c(0., 18., 45., 9., "DESENHISTA", v(&t.drawn_by)),
                c(45., 18., 45., 9., "VERIFICADO", v(&t.checked_by)),
                c(90., 18., 45., 9., "APROVADO", v(&t.approved_by)),
                c(135., 18., 40., 9., "DATA", v(&t.date)),
                c(0., 9., 25., 9., "REVISÃO", v(&t.revision)),
                c(25., 9., 25., 9., "FOLHA", format!("{}/{}", get("folha"), get("folhas"))),
                c(50., 9., 25., 9., "FORMATO", get("formato")),
                c(75., 9., 40., 9., "MASSA", get("massa")),
                c(0., 0., 115., 9., "OBSERVAÇÕES", v(&t.notes)),
                c(115., 0., 60., 18., "PROJEÇÃO", String::new()),
            ],
            Some((115., 0., 60.)),
        ),
        TitleStyle::Ansi => (
            178.,
            vec![
                Cell { size: 4.2, ..c(0., 26., 100., 14., "", v(&t.company)) },
                Cell { size: 4.0, ..c(100., 26., 78., 14., "TITLE", v(&t.title)) },
                c(0., 17., 20., 9., "SIZE", get("formato").replace("ANSI ", "").chars().take(1).collect()),
                c(20., 17., 30., 9., "CAGE CODE", String::new()),
                c(50., 17., 98., 9., "DWG NO", v(&t.pn)),
                c(148., 17., 30., 9., "REV", v(&t.revision)),
                c(0., 8., 40., 9., "SCALE", get("escala")),
                c(40., 8., 50., 9., "WEIGHT", get("massa")),
                c(90., 8., 88., 9., "SHEET", format!("{} OF {}", get("folha"), get("folhas"))),
                c(0., 0., 60., 8., "DRAWN", v(&t.drawn_by)),
                c(60., 0., 60., 8., "CHECKED", v(&t.checked_by)),
                c(120., 0., 58., 8., "DATE", v(&t.date)),
            ],
            None,
        ),
        TitleStyle::Simples => (
            150.,
            vec![
                Cell { size: 3.6, ..c(0., 9., 150., 9., "TÍTULO", v(&t.title)) },
                c(0., 0., 60., 9., "CÓDIGO", v(&t.pn)),
                c(60., 0., 30., 9., "ESCALA", get("escala")),
                c(90., 0., 30., 9., "DATA", v(&t.date)),
                c(120., 0., 30., 9., "FOLHA", format!("{}/{}", get("folha"), get("folhas"))),
            ],
            None,
        ),
    };
    let x0 = w - r - bw;
    let y0 = r;
    let top = cells.iter().map(|k| k.y + k.h).fold(0., f64::max);
    o.rect([x0, y0], [w - r, y0 + top], Style::Thick);
    for k in &cells {
        o.rect([x0 + k.x, y0 + k.y], [x0 + k.x + k.w, y0 + k.y + k.h], Style::Thin);
        if !k.label.is_empty() {
            // folga para o acento da maiúscula ("TÍTULO") não encostar na linha de cima
            o.text([x0 + k.x + 1.2, y0 + k.y + k.h - 2.8], k.label.to_string(), 1.8, 0., Align::Left);
        }
        // texto que não cabe diminui
        let mut s = k.size;
        while s > 1.6 && text_width(&k.value, s) > k.w - 2.4 {
            s -= 0.2;
        }
        let ty = if k.label.is_empty() { y0 + k.y + (k.h - s) / 2. } else { y0 + k.y + 1.6 };
        o.text([x0 + k.x + 1.2, ty], k.value.clone(), s, 0., Align::Left);
    }
    // quadro de tolerâncias gerais (ANSI): à esquerda da legenda
    if t.style == TitleStyle::Ansi {
        let (bx, bh) = (x0 - 70., top);
        o.rect([bx, y0], [x0, y0 + bh], Style::Thick);
        for (i, line) in ["UNLESS OTHERWISE SPECIFIED:", "DIMENSIONS ARE IN MILLIMETERS", "TOLERANCES: X.X ±0.1  X.XX ±0.05", "ANGLES ±0.5°", if d.projection == crate::novo::Projecao::Terceiro { "THIRD ANGLE PROJECTION" } else { "FIRST ANGLE PROJECTION" }].iter().enumerate() {
            o.text([bx + 1.5, y0 + bh - 5. - i as f64 * 5.5], line.to_string(), 2.0, 0., Align::Left);
        }
    }
    // símbolo do 1º diedro: tronco de cone de frente e de lado
    let (sx, sy, sw) = diedro.map(|(x, y, ww)| (x0 + x, y0 + y, ww)).unwrap_or((w - r - 30., y0 + top + 2., 28.));
    simbolo_diedro(o, d, sx, sy, sw, 1.);
}

/// Símbolo do método de projeção com a base em (`sx`, `sy`), centrado na largura `sw`; `k` escala.
fn simbolo_diedro(o: &mut Out, d: &Drawing, sx: f64, sy: f64, sw: f64, k: f64) {
    // 1º diedro: cone à esquerda e círculos à direita; 3º diedro: trocados
    let terceiro = d.projection == crate::novo::Projecao::Terceiro;
    let cx = sx + sw * if terceiro { 0.68 } else { 0.32 };
    let cy = sy + 8. * k;
    o.line(vec![[cx - 7. * k, cy - 3. * k], [cx + 3. * k, cy - 5. * k], [cx + 3. * k, cy + 5. * k], [cx - 7. * k, cy + 3. * k], [cx - 7. * k, cy - 3. * k]], Style::Visible);
    let ex = sx + sw * if terceiro { 0.28 } else { 0.72 };
    o.line(crate::source::circle([ex, cy], 5. * k), Style::Visible);
    o.line(crate::source::circle([ex, cy], 3. * k), Style::Visible);
    o.text([sx + sw / 2., sy + 0.4 * k], d.projection.curto().to_string(), 2.2 * k.min(1.), 0., Align::Center);
}

/// Carimbo ou folha importados (B602): o desenho do arquivo, com a aparência da linha sobre a da
/// camada, e os valores nos campos ligados.
fn arte_importada(o: &mut Out, a: &crate::carimbo::Arte, origem: V2, fields: &std::collections::HashMap<String, String>) {
    use crate::camadas::{Aparencia, TipoTraco};
    use crate::carimbo::{encaixar_campo, TextoArte, FOLGA};
    use crate::modelo_folha::Alinhamento;
    let p = |q: V2| [q[0] + origem[0], q[1] + origem[1]];
    let ligada = |c: &str| a.camada(c).is_none_or(|k| k.ligada);
    let da_camada = |c: &str| a.camada(c).map(|k| k.estilo).unwrap_or_default();
    let alinha = |al: Alinhamento| match al {
        Alinhamento::Esquerda => Align::Left,
        Alinhamento::Centro => Align::Center,
        Alinhamento::Direita => Align::Right,
    };
    o.reset(None);
    for (camada, pts) in a.cheios.iter().filter(|c| ligada(&c.0)) {
        o.color = da_camada(camada).cor;
        o.fill(pts.iter().map(|q| p(*q)).collect());
    }
    for t in a.tracos.iter().filter(|t| ligada(&t.camada)) {
        let ap: Aparencia = t.estilo.sobre(&da_camada(&t.camada));
        o.color = ap.cor;
        o.width = ap.espessura.filter(|w| *w > 0.);
        let style = match ap.tipo {
            Some(TipoTraco::Tracejada) => Style::Hidden,
            Some(TipoTraco::TracoPonto) => Style::Center,
            _ => Style::Thin,
        };
        o.line(t.pts.iter().map(|q| p(*q)).collect(), style);
    }
    o.reset(None);
    let fixo = |o: &mut Out, t: &TextoArte| {
        o.tcolor = t.cor;
        let (s, c) = t.angulo.to_radians().sin_cos();
        for (i, l) in t.texto.lines().enumerate() {
            let desce = i as f64 * t.altura * 1.4;
            o.text(p([t.pos[0] + desce * s, t.pos[1] - desce * c]), l.to_string(), t.altura, t.angulo, alinha(t.alinhar));
        }
    };
    for t in a.textos.iter().filter(|t| ligada(&t.camada)) {
        fixo(o, t);
    }
    for c in &a.campos {
        if !c.ligado || c.propriedade.is_empty() {
            if let Some(t) = c.amostra.as_ref().filter(|t| ligada(&t.camada)) {
                fixo(o, t);
            }
            continue;
        }
        let e = encaixar_campo(c, &crate::resolve(&c.propriedade, fields));
        let (lo, hi) = c.caixa;
        let x = match c.alinhar {
            Alinhamento::Esquerda => lo[0] + FOLGA,
            Alinhamento::Centro => (lo[0] + hi[0]) / 2.,
            Alinhamento::Direita => hi[0] - FOLGA,
        };
        let topo = (lo[1] + hi[1]) / 2. + e.alto() / 2.;
        o.tcolor = c.amostra.as_ref().and_then(|t| t.cor);
        let antes = o.bold;
        o.bold = c.negrito;
        for (i, l) in e.linhas.iter().enumerate() {
            o.text(p([x, topo - e.altura - i as f64 * e.altura * 1.4]), l.clone(), e.altura, 0., alinha(c.alinhar));
        }
        o.bold = antes;
    }
    o.reset(None);
}

/// Bloco de título montado por caixas (B512): contorno grosso, divisórias finas e o conteúdo de cada
/// célula (texto com campos, logotipo, tabela de revisões ou diedro).
fn bloco_do_modelo(o: &mut Out, d: &Drawing, m: &crate::modelo_folha::ModeloFolha, folha: V2, fields: &std::collections::HashMap<String, String>, dir: Option<&std::path::Path>) {
    use crate::modelo_folha::{Alinhamento, Conteudo};
    let origem = m.origem_do_bloco(folha);
    let (blo, bhi) = m.bloco.caixa(origem);
    for dv in m.bloco.divisorias(origem) {
        o.seg(dv.de, dv.ate, Style::Thin);
    }
    o.rect(blo, bhi, Style::Thick);
    // altura do texto "do estilo do desenho": a das cotas, um pouco menor (como na legenda pronta)
    let padrao = (d.text_height * 0.86).max(1.8);
    for (_, (lo, hi), cel) in m.bloco.celulas(origem) {
        let (cw, ch) = (hi[0] - lo[0], hi[1] - lo[1]);
        let tem_rotulo = !cel.rotulo.trim().is_empty();
        let rot = if tem_rotulo { (1.8_f64).min(ch * 0.4) } else { 0. };
        if tem_rotulo {
            o.text([lo[0] + 1.2, hi[1] - rot - 0.6], crate::resolve(&cel.rotulo, fields), rot, 0., Align::Left);
        }
        // área útil abaixo do rótulo
        let util_hi = if tem_rotulo { hi[1] - rot - 1.0 } else { hi[1] };
        match &cel.conteudo {
            Conteudo::Texto => {
                let valor = crate::resolve(&cel.texto, fields);
                let linhas: Vec<&str> = valor.lines().collect();
                if linhas.is_empty() {
                    continue;
                }
                let n = linhas.len() as f64;
                let mut s = if cel.altura > 0. { cel.altura } else { padrao };
                // texto que não cabe diminui (largura e altura)
                let largura = |s: f64| linhas.iter().map(|l| text_width(l, s)).fold(0., f64::max);
                while s > 1.4 && (largura(s) > cw - 2.4 || n * s * 1.4 > util_hi - lo[1] - 0.8) {
                    s -= 0.1;
                }
                let (x, al) = match cel.alinhar {
                    Alinhamento::Esquerda => (lo[0] + 1.2, Align::Left),
                    Alinhamento::Centro => ((lo[0] + hi[0]) / 2., Align::Center),
                    Alinhamento::Direita => (hi[0] - 1.2, Align::Right),
                };
                // bloco de linhas centrado na vertical da área útil (com rótulo, um pouco abaixo)
                let alto = n * s * 1.4 - s * 0.4;
                let base0 = (lo[1] + util_hi) / 2. + alto / 2. - s;
                let antes = o.bold;
                o.bold = cel.negrito;
                // nem no menor tamanho coube: quebra ou corta, sem passar da caixa (B602)
                if s <= 1.4 && (largura(s) > cw - 2.4 || n * s * 1.4 > util_hi - lo[1] - 0.8) {
                    let e = crate::carimbo::encaixar(&valor, cw - 2.4, util_hi - lo[1] - 0.8, s, s);
                    let topo = (lo[1] + util_hi) / 2. + e.alto() / 2.;
                    for (i, l) in e.linhas.iter().enumerate() {
                        o.text([x, topo - e.altura - i as f64 * e.altura * 1.4], l.clone(), e.altura, 0., al);
                    }
                } else {
                    for (i, l) in linhas.iter().enumerate() {
                        o.text([x, base0 - i as f64 * s * 1.4], l.to_string(), s, 0., al);
                    }
                }
                o.bold = antes;
            }
            Conteudo::Imagem { caminho } => {
                let cam = fenkra_montagem::load::full_path(dir, caminho);
                let ret = (!caminho.is_empty()).then(|| crate::logo::carregar(&cam)).flatten();
                match ret {
                    Some(r) => {
                        // cabe na célula com 1 mm de folga, mantendo a proporção, centrado
                        let (aw, ah) = (cw - 2., util_hi - lo[1] - 2.);
                        let px = (aw / r.largura as f64).min(ah / r.altura as f64);
                        if px <= 0. {
                            continue;
                        }
                        let x0 = lo[0] + 1. + (aw - px * r.largura as f64) / 2.;
                        let y1 = util_hi - 1. - (ah - px * r.altura as f64) / 2.;
                        let antes = o.color;
                        for &(lin, c0, c1, cor) in &r.trechos {
                            let (xa, xb) = (x0 + c0 as f64 * px, x0 + c1 as f64 * px);
                            let (ya, yb) = (y1 - (lin + 1) as f64 * px, y1 - lin as f64 * px);
                            o.color = Some(cor);
                            o.fill(vec![[xa, ya], [xb, ya], [xb, yb], [xa, yb]]);
                        }
                        o.color = antes;
                    }
                    None => {
                        // sem arquivo: a marca do lugar do logotipo (não some sem aviso)
                        o.seg([lo[0] + 1., lo[1] + 1.], [hi[0] - 1., util_hi - 1.], Style::Thin);
                        o.seg([lo[0] + 1., util_hi - 1.], [hi[0] - 1., lo[1] + 1.], Style::Thin);
                    }
                }
            }
            Conteudo::Revisoes { linhas } => {
                let n = (*linhas).max(1) as usize;
                let fracoes = [0.12, 0.5, 0.2, 0.18];
                let cab = ["REV", "DESCRIÇÃO", "DATA", "AUTOR"];
                let rh = (util_hi - lo[1]) / (n + 1) as f64;
                let s = (d.text_height * 0.8).min(rh * 0.6).max(1.2);
                let mut xs = vec![lo[0]];
                for f in fracoes {
                    xs.push(xs.last().unwrap() + f * cw);
                }
                for k in 1..fracoes.len() {
                    o.seg([xs[k], lo[1]], [xs[k], util_hi], Style::Thin);
                }
                for i in 0..=n {
                    let y = util_hi - (i + 1) as f64 * rh;
                    if i < n {
                        o.seg([lo[0], y], [hi[0], y], Style::Thin);
                    }
                }
                let celula = |o: &mut Out, k: usize, y_topo: f64, t: &str| {
                    let largura = xs[k + 1] - xs[k] - 1.6;
                    let mut ss = s;
                    while ss > 1.0 && text_width(t, ss) > largura {
                        ss -= 0.1;
                    }
                    o.text([xs[k] + 0.8, y_topo - rh / 2. - ss / 2.], t.to_string(), ss, 0., Align::Left);
                };
                for (k, t) in cab.iter().enumerate() {
                    celula(o, k, util_hi, t);
                }
                let ult: Vec<&crate::modelo_folha::Revisao> = d.revisoes.iter().rev().take(n).collect();
                // a mais nova embaixo, como nas tabelas de revisão sobre a legenda
                for (i, rv) in ult.iter().rev().enumerate() {
                    let y = util_hi - (i + 1) as f64 * rh;
                    for (k, t) in [&rv.rev, &rv.descricao, &rv.data, &rv.autor].iter().enumerate() {
                        celula(o, k, y, t);
                    }
                }
            }
            Conteudo::Diedro => {
                let k = ((util_hi - lo[1]) / 16.).min(cw / 30.).clamp(0.3, 1.5);
                let alto = 16. * k;
                simbolo_diedro(o, d, lo[0], lo[1] + ((util_hi - lo[1]) - alto).max(0.) / 2., cw, k);
            }
        }
    }
}

/// Rugosidade com campos extras (B251), nas posições do símbolo: valor (com a amostragem) em cima da
/// barra; método, direção das estrias e sobremedida embaixo. A direção é desenhada com linhas, não
/// com texto, para sair igual em PDF, SVG e DXF.
fn rough_extended(o: &mut Out, p: V2, text: &str, r: &crate::simbolos::DwgRough, s: f64) {
    use crate::simbolos::RugTipo;
    let h = s * 1.4;
    let valor = crate::simbolos::rug_linha_do_valor(text, r);
    let x0 = p[0] + h * 0.9;
    let yb = p[1] + h * 1.6;
    let metodo = r.metodo.trim();
    let sob = r.sobremedida.trim();
    // a barra cobre o valor e a linha de baixo (método + sobremedida)
    let baixo = text_width(metodo, s) + if sob.is_empty() { 0. } else { text_width(sob, s) + s } + if r.direcao.trim().is_empty() { 0. } else { s * 1.6 };
    let outras: Vec<&str> = r.outras.iter().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
    let fim = x0 + outras.iter().map(|l| text_width(l, s)).fold(text_width(&valor, s), f64::max).max(baixo) + 1.;
    match r.tipo {
        RugTipo::Qualquer => {
            o.line(vec![[p[0] - h * 0.6, p[1] + h * 0.6], p, [x0, yb], [fim, yb]], Style::Thin);
            o.seg([p[0] - h * 0.6, p[1] + h * 0.6], [p[0] + h * 0.35, p[1] + h * 0.6], Style::Thin);
        }
        RugTipo::ComRemocao | RugTipo::SemRemocao => {
            // triângulo fechado: as duas pernas à mesma altura, unidas pela barra
            o.line(vec![[p[0] - h * 0.9, yb], p, [x0, yb]], Style::Thin);
            o.seg([p[0] - h * 0.9, yb], [fim, yb], Style::Thin);
            if r.tipo == RugTipo::SemRemocao {
                o.line(circle([p[0], p[1] + h * 0.85], h * 0.4), Style::Thin);
            }
        }
    }
    o.text([x0 + 0.5, yb + 0.6], valor, s, 0., Align::Left);
    // B149: as outras exigências empilhadas acima da primeira
    for (k, l) in outras.iter().enumerate() {
        o.text([x0 + 0.5, yb + 0.6 + (k + 1) as f64 * s * 1.5], l.to_string(), s, 0., Align::Left);
    }

    let mut x = x0 + 0.5;
    let y1 = yb - s * 1.5;
    if !metodo.is_empty() {
        o.text([x, y1], metodo.to_string(), s, 0., Align::Left);
        x += text_width(metodo, s) + s * 0.5;
    }
    // direção das estrias: símbolo de linhas ou a letra (M, C, R)
    let dir = r.direcao.trim();
    if !dir.is_empty() {
        let (cx, cy, k) = (x + s * 0.6, y1 + s * 0.35, s * 0.5);
        match dir {
            "=" => {
                o.seg([cx - k, cy + k * 0.35], [cx + k, cy + k * 0.35], Style::Thin);
                o.seg([cx - k, cy - k * 0.35], [cx + k, cy - k * 0.35], Style::Thin);
            }
            "⊥" => {
                o.seg([cx - k, cy - k], [cx + k, cy - k], Style::Thin);
                o.seg([cx, cy - k], [cx, cy + k], Style::Thin);
            }
            "X" => {
                o.seg([cx - k, cy - k], [cx + k, cy + k], Style::Thin);
                o.seg([cx - k, cy + k], [cx + k, cy - k], Style::Thin);
            }
            letra => o.text([cx, y1], letra.to_string(), s, 0., Align::Center),
        }
        x += s * 1.6;
    }
    if !sob.is_empty() {
        o.text([x, y1], sob.to_string(), s, 0., Align::Left);
    }
}

/// Segmentos de hachura de uma vista: contornos agrupados por peça (`groups[i]` é a peça do
/// contorno i; faltando, tudo é a peça 0), cada grupo com o ângulo/passo que o estilo da vista dá.
pub fn view_hatch(v: &View, loops: &[Vec<V2>], groups: &[usize]) -> Vec<(V2, V2)> {
    let ngroups = groups.iter().copied().max().map_or(1, |m| m + 1);
    let mut out = vec![];
    for g in 0..ngroups {
        let mine: Vec<Vec<V2>> = loops.iter().enumerate().filter(|(i, _)| groups.get(*i).copied().unwrap_or(0) == g).map(|(_, l)| l.clone()).collect();
        if mine.is_empty() {
            continue;
        }
        let (ang, step) = v.hatch.for_group(g);
        match v.hatch.pattern() {
            HatchPattern::Linhas => out.extend(hatch_at(&mine, step, ang)),
            HatchPattern::Cruzada => {
                out.extend(hatch_at(&mine, step, ang));
                out.extend(hatch_at(&mine, step, ang + 90.));
            }
            // traço denso: as linhas quase se tocam e a face lê como preenchida
            HatchPattern::Solida => out.extend(hatch_at(&mine, 0.3, ang)),
        }
    }
    out
}

/// Segmentos de hachura a 45° dentro dos contornos (regra par/ímpar).
pub fn hatch(loops: &[Vec<V2>], step: f64) -> Vec<(V2, V2)> {
    hatch_at(loops, step, crate::HATCH_ANGLE)
}

/// Segmentos de hachura num ângulo qualquer (graus, anti-horário), regra par/ímpar.
pub fn hatch_at(loops: &[Vec<V2>], step: f64, angle: f64) -> Vec<(V2, V2)> {
    // gira -ângulo para hachurar com linhas horizontais
    let (s, c) = angle.to_radians().sin_cos();
    let step = step.max(0.05);
    let rot = |p: V2| [p[0] * c + p[1] * s, -p[0] * s + p[1] * c];
    let back = |p: V2| [p[0] * c - p[1] * s, p[0] * s + p[1] * c];
    let edges: Vec<(V2, V2)> = loops
        .iter()
        .flat_map(|lp| {
            let r: Vec<V2> = lp.iter().map(|p| rot(*p)).collect();
            let n = r.len();
            (0..n).map(move |i| (r[i], r[(i + 1) % n]))
        })
        .collect();
    if edges.is_empty() {
        return vec![];
    }
    let ymin = edges.iter().map(|e| e.0[1].min(e.1[1])).fold(f64::MAX, f64::min);
    let ymax = edges.iter().map(|e| e.0[1].max(e.1[1])).fold(f64::MIN, f64::max);
    let mut out = vec![];
    let mut y = (ymin / step).floor() * step + step * 0.5;
    while y < ymax {
        let mut xs: Vec<f64> = edges
            .iter()
            .filter(|(a, b)| (a[1] <= y) != (b[1] <= y))
            .map(|(a, b)| a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]))
            .collect();
        xs.sort_by(f64::total_cmp);
        for pair in xs.chunks(2) {
            if let [x1, x2] = pair {
                out.push((back([*x1, y]), back([*x2, y])));
            }
        }
        y += step;
    }
    out
}

/// Centro e raio de uma polilinha que é um arco (três pontos e conferência dos outros).
pub fn arc_center(pl: &[V2]) -> Option<(V2, f64)> {
    let n = pl.len();
    if n < 5 {
        return None;
    }
    let (a, b, c) = (pl[0], pl[n / 2], pl[n - 1]);
    let (a, b, c) = if (a[0] - c[0]).abs() + (a[1] - c[1]).abs() < 1e-6 { (pl[0], pl[n / 3], pl[2 * n / 3]) } else { (a, b, c) };
    let d = 2. * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]));
    if d.abs() < 1e-9 {
        return None;
    }
    let sq = |p: V2| p[0] * p[0] + p[1] * p[1];
    let ux = (sq(a) * (b[1] - c[1]) + sq(b) * (c[1] - a[1]) + sq(c) * (a[1] - b[1])) / d;
    let uy = (sq(a) * (c[0] - b[0]) + sq(b) * (a[0] - c[0]) + sq(c) * (b[0] - a[0])) / d;
    let r = ((a[0] - ux).powi(2) + (a[1] - uy).powi(2)).sqrt();
    let ok = pl.iter().all(|p| (((p[0] - ux).powi(2) + (p[1] - uy).powi(2)).sqrt() - r).abs() < r * 0.02 + 1e-3);
    (ok && r < 1e5).then_some(([ux, uy], r))
}

/// Tolerância (mm do modelo) para dizer que uma âncora ainda cai sobre um vértice da vista.
pub const ANCHOR_TOL: f64 = 0.02;

/// Pontos a que uma cota ou balão pode se prender: extremos das polilinhas projetadas e centros
/// de arco (mm no plano da vista). É a mesma lista do snap da folha.
pub fn anchor_candidates(p: &Proj) -> Vec<V2> {
    let mut out = vec![];
    for (pl, _) in &p.lines {
        let n = pl.len();
        if n == 0 {
            continue;
        }
        out.push(pl[0]);
        out.push(pl[n - 1]);
        if n > 2 {
            if let Some((c, _)) = arc_center(pl) {
                out.push(c);
            }
        }
    }
    out
}

fn near2(a: V2, b: V2) -> bool {
    v2len(v2sub(a, b)) <= ANCHOR_TOL
}

/// O ponto 3D ainda projeta sobre um vértice da vista?
pub fn point_on_geometry(p: &Proj, a3: V3) -> bool {
    let Some(ax) = p.axes else { return false };
    let q = ax.project(a3);
    anchor_candidates(p).into_iter().any(|c| near2(c, q))
}

/// Quais âncoras da cota ainda caem sobre a geometria da vista. Raio e diâmetro conferem o centro
/// de um arco e o ponto sobre ele. Sem projeção (vista com erro) todas contam como quebradas.
pub fn dim_anchors_ok(dm: &Dim, p: &Proj) -> Vec<bool> {
    let Some(ax) = p.axes else { return vec![false; dm.anchors.len()] };
    let q: Vec<V2> = crate::lote::ancoras(dm, p).iter().map(|a| ax.project(*a)).collect();
    if matches!(dm.kind, DimKind::Radius | DimKind::Diameter) && q.len() >= 2 {
        let arcs: Vec<(V2, f64)> = p.lines.iter().filter_map(|(pl, _)| arc_center(pl)).collect();
        // furos com rebaixo têm dois círculos no mesmo centro: a borda vale em qualquer um deles
        let mesmos: Vec<&(V2, f64)> = arcs.iter().filter(|(c, _)| near2(*c, q[0])).collect();
        let on = mesmos.iter().any(|(c, r)| (v2len(v2sub(q[1], *c)) - r).abs() <= ANCHOR_TOL.max(r * 0.01));
        return vec![!mesmos.is_empty(), on];
    }
    let cands = anchor_candidates(p);
    q.iter().map(|a| cands.iter().any(|c| near2(*c, *a))).collect()
}

/// Os `n` candidatos de âncora mais próximos de `near` (plano da vista), do mais perto ao mais longe.
pub fn nearest_candidates(p: &Proj, near: V2, n: usize) -> Vec<V2> {
    let mut c = anchor_candidates(p);
    c.sort_by(|a, b| v2len(v2sub(*a, near)).total_cmp(&v2len(v2sub(*b, near))));
    c.dedup_by(|a, b| near2(*a, *b));
    c.truncate(n);
    c
}

/// Ponto 3D com a posição `q` no plano da vista e a profundidade que `old` já tinha.
pub fn with_depth(ax: &crate::source::Axes, q: V2, old: V3) -> V3 {
    let flat = ax.unproject(q);
    let z = crate::source::dot(old, ax.toward);
    crate::source::add(flat, crate::source::scale3(ax.toward, z))
}

/// Reatribui a âncora `idx` da cota ao ponto `q` (plano da vista). Raio/diâmetro: `idx` 0 move o
/// centro; `idx` 1 recoloca o ponto do arco na direção em que estava. Devolve se a âncora existia.
pub fn reassign_dim_anchor(d: &mut Drawing, dim: Id, idx: usize, q: V2, p: &Proj) -> bool {
    let Some(ax) = p.axes else { return false };
    let Some(dm) = d.dims.iter_mut().find(|x| x.id == dim) else { return false };
    let Some(old) = dm.anchors.get(idx).copied() else { return false };
    dm.anchors[idx] = with_depth(&ax, q, old);
    dm.opcoes.ordem.clear();
    dm.loose = false;
    true
}

/// Reatribui a ponta presa de uma nota (balão, chamada) ao ponto `q` da vista dela.
pub fn reassign_note_anchor(d: &mut Drawing, note: Id, q: V2, p: &Proj) -> bool {
    let Some(ax) = p.axes else { return false };
    let Some(n) = d.notes.iter_mut().find(|x| x.id == note) else { return false };
    let Some(old) = n.anchor3 else { return false };
    n.anchor3 = Some(with_depth(&ax, q, old));
    n.snapped = true;
    true
}

fn dot2(a: V2, b: V2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn dimension(o: &mut Out, dm: &Dim, pts: &[V2], text: &str, th: f64) {
    let a = th * 0.9;
    let gap = 1.;
    let over = 1.5;
    // setas: quais e de que lado
    let (first, second) = match dm.arrows {
        3 => (true, false),
        4 => (false, true),
        5 => (false, false),
        _ => (true, true),
    };
    // meia cota (B149): o primeiro ponto é o eixo; sem a seta e a linha de chamada dele
    let meia = dm.opcoes.meia && matches!(dm.kind, DimKind::Horizontal | DimKind::Vertical | DimKind::Aligned);
    let first = first && !meia;
    if dm.opcoes.ordenada && pts.len() >= 2 {
        return ordenada(o, dm, pts[1], text, th);
    }
    match dm.kind {
        DimKind::Horizontal | DimKind::Vertical | DimKind::Aligned => {
            let (p1, p2) = (pts[0], pts[1]);
            // direção da cota e normal (para o lado do afastamento)
            let (u, n) = match dm.kind {
                DimKind::Horizontal => ([1., 0.], [0., 1.]),
                DimKind::Vertical => ([0., 1.], [-1., 0.]),
                _ => {
                    let u = v2unit(v2sub(p2, p1));
                    (u, [-u[1], u[0]])
                }
            };
            // linha de cota a `offset` do ponto mais afastado no sentido da normal
            let base = dot2(p1, n).max(dot2(p2, n));
            let base = if dm.offset >= 0. { base + dm.offset } else { dot2(p1, n).min(dot2(p2, n)) + dm.offset };
            let q1 = v2add(p1, v2mul(n, base - dot2(p1, n)));
            let q2 = v2add(p2, v2mul(n, base - dot2(p2, n)));
            let sg = if dm.offset >= 0. { 1. } else { -1. };
            for (k, (p, q)) in [(p1, q1), (p2, q2)].into_iter().enumerate() {
                if meia && k == 0 {
                    continue;
                }
                let dir = v2unit(v2sub(q, p));
                if v2len(v2sub(q, p)) > gap {
                    o.seg(v2add(p, v2mul(dir, gap)), v2add(q, v2mul(n, over * sg)), Style::Thin);
                } else {
                    o.seg(q, v2add(q, v2mul(n, over * sg)), Style::Thin);
                }
            }
            o.seg(q1, q2, Style::Thin);
            let d = v2sub(q2, q1);
            let ud = v2unit(d);
            if meia {
                // a linha de cota passa um pouco do eixo, sem seta
                o.seg(q1, v2sub(q1, v2mul(ud, 2. * a)), Style::Thin);
            }

            let inside = match dm.arrows {
                1 => true,
                2 => false,
                _ => v2len(d) > 2. * a + 0.5,
            };
            if inside {
                if first {
                    o.arrow(q1, v2mul(d, -1.), a);
                }
                if second {
                    o.arrow(q2, d, a);
                }
            } else {
                // setas por fora, com um trecho de linha além de cada uma
                if first {
                    o.arrow(q1, d, a);
                    o.seg(q1, v2sub(q1, v2mul(ud, 2. * a)), Style::Thin);
                }
                if second {
                    o.arrow(q2, v2mul(d, -1.), a);
                    o.seg(q2, v2add(q2, v2mul(ud, 2. * a)), Style::Thin);
                }
            }
            let mid = v2mul(v2add(q1, q2), 0.5);
            // texto paralelo à cota, legível (de baixo ou da direita)
            let mut ang = u[1].atan2(u[0]).to_degrees();
            let mut nn = n;
            if ang > 90.01 || ang < -89.99 {
                ang -= 180. * ang.signum();
                nn = v2mul(n, -1.);
            }
            let up = if dot2(nn, n) * sg > 0. { 0.8 } else { -(th + 0.8) };
            let rn = [-(ang.to_radians().sin()), ang.to_radians().cos()];
            let mut tp = v2add(mid, v2mul(rn, up));
            if let Some(off) = dm.text_pos {
                // texto arrastado: a linha de cota se estende até ele (ou uma chamada, se saiu de perto)
                tp = v2add(tp, off);
                let t = dot2(v2sub(tp, q1), ud);
                let side = dot2(v2sub(tp, q1), n).abs();
                let half = text_width(text, th) / 2.;
                if side < th * 2.5 {
                    if t + half > v2len(d) {
                        o.seg(q2, v2add(q1, v2mul(ud, t + half)), Style::Thin);
                    }
                    if t - half < 0. {
                        o.seg(q1, v2add(q1, v2mul(ud, t - half)), Style::Thin);
                    }
                } else {
                    let near = v2add(q1, v2mul(ud, t.clamp(0., v2len(d))));
                    o.seg(near, v2add(tp, v2mul(rn, th * 0.4)), Style::Thin);
                }
            }
            o.text(tp, text.to_string(), th, ang, Align::Center);
        }
        DimKind::Radius | DimKind::Diameter => {
            let (c, p) = (pts[0], pts[1]);
            let u = v2unit(v2sub(p, c));
            let r = v2len(v2sub(p, c));
            let out_len = dm.offset.max(4.);
            let tail0 = v2add(p, v2mul(u, out_len));
            // texto arrastado: o cotovelo vai junto
            let tail = dm.text_pos.map(|off| v2add(tail0, off)).unwrap_or(tail0);
            if dm.kind == DimKind::Diameter {
                let p0 = v2sub(c, v2mul(u, r));
                o.seg(p0, p, Style::Thin);
                if first && dm.arrows != 5 {
                    o.arrow(p0, v2mul(u, -1.), a);
                }
            } else {
                o.seg(c, p, Style::Thin);
            }
            o.seg(p, tail, Style::Thin);
            if second && dm.arrows != 5 {
                if dm.arrows == 2 {
                    // por fora: a seta chega no arco vindo de dentro
                    o.arrow(p, v2mul(u, -1.), a);
                } else {
                    o.arrow(p, u, a);
                }
            }
            let right = tail[0] >= p[0] - 1e-9;
            let shelf = v2add(tail, [if right { text_width(text, th) + 1. } else { -(text_width(text, th) + 1.) }, 0.]);
            o.seg(tail, shelf, Style::Thin);
            let al = if right { Align::Left } else { Align::Right };
            o.text([tail[0] + if right { 0.5 } else { -0.5 }, tail[1] + 0.8], text.to_string(), th, 0., al);
        }
        DimKind::Angle => {
            let (c, p1, p2) = (pts[0], pts[1], pts[2]);
            let r = v2len(v2sub(p1, c)).min(v2len(v2sub(p2, c))).max(5.) * 0.6 + dm.offset;
            let a1 = (p1[1] - c[1]).atan2(p1[0] - c[0]);
            let mut a2 = (p2[1] - c[1]).atan2(p2[0] - c[0]);
            let mut sweep = a2 - a1;
            while sweep <= -std::f64::consts::PI {
                sweep += std::f64::consts::TAU;
            }
            while sweep > std::f64::consts::PI {
                sweep -= std::f64::consts::TAU;
            }
            a2 = a1 + sweep;
            let arc: Vec<V2> = (0..=32)
                .map(|i| {
                    let t = a1 + (a2 - a1) * i as f64 / 32.;
                    [c[0] + r * t.cos(), c[1] + r * t.sin()]
                })
                .collect();
            for (p, ang) in [(p1, a1), (p2, a2)] {
                let e = [c[0] + (r + over) * ang.cos(), c[1] + (r + over) * ang.sin()];
                if v2len(v2sub(p, c)) < r {
                    o.seg(p, e, Style::Thin);
                }
            }
            let s = sweep.signum();
            if first {
                o.arrow(arc[0], [s * a1.sin(), -s * a1.cos()], a);
            }
            if second {
                o.arrow(arc[32], [-s * a2.sin(), s * a2.cos()], a);
            }
            o.line(arc, Style::Thin);
            let am = (a1 + a2) / 2.;
            let mut tp = [c[0] + (r + th) * am.cos(), c[1] + (r + th) * am.sin() - th / 2.];
            if let Some(off) = dm.text_pos {
                tp = v2add(tp, off);
            }
            o.text(tp, text.to_string(), th, 0., Align::Center);
        }
    }
}

/// Cota ordenada: uma chamada reta até o nível comum e o valor na ponta, sem linha de cota. Texto
/// afastado do vizinho ganha um joelho.
fn ordenada(o: &mut Out, dm: &Dim, p: V2, text: &str, th: f64) {
    let vertical = dm.kind == DimKind::Vertical;
    let n = if vertical { [-1., 0.] } else { [0., 1.] };
    let sg = if dm.offset >= 0. { 1. } else { -1. };
    let dir = v2mul(n, sg);
    let fim = v2add(p, v2mul(n, dm.offset));
    let desvio = dm.text_pos.unwrap_or([0., 0.]);
    let ponta = v2add(fim, desvio);
    if v2len(desvio) > 1e-6 {
        let joelho = v2add(fim, v2mul(dir, -4.));
        o.line(vec![v2add(p, dir), joelho, ponta], Style::Thin);
    } else {
        o.seg(v2add(p, dir), ponta, Style::Thin);
    }
    let base = v2add(ponta, dir);
    let (at, ang, align) = if vertical {
        ([base[0], base[1] - th * 0.4], 0., if sg > 0. { Align::Right } else { Align::Left })
    } else {
        ([base[0] + th * 0.4, base[1]], 90., if sg > 0. { Align::Left } else { Align::Right })
    };
    o.text(at, text.to_string(), th, ang, align);
}

/// Retângulo de tamanho (w, h) com o ponto de ancoragem do estilo em `at` (y para cima).
fn anchored(at: V2, w: f64, h: f64, st: &PmiStyle) -> (V2, V2) {
    let (col, row) = ((st.anchor.min(8) % 3) as f64, (st.anchor.min(8) / 3) as f64);
    // deslocamento fino: x para a direita, y para baixo (como na tela)
    let x0 = at[0] + st.nudge[0] as f64 - w * col / 2.;
    let top = at[1] - st.nudge[1] as f64 + h * row / 2.;
    ([x0, top - h], [x0 + w, top])
}

/// Contorno da moldura (y para cima) em volta de lo–hi.
fn frame_paths(f: PmiFrame, lo: V2, hi: V2) -> Vec<(Vec<V2>, bool)> {
    f.paths(lo[0], -hi[1], hi[0], -lo[1]).into_iter().map(|(v, c)| (v.into_iter().map(|q| [q[0], -q[1]]).collect(), c)).collect()
}

/// Fundo e moldura de uma caixa de anotação; devolve o retângulo de fora.
fn frame_box(o: &mut Out, lo: V2, hi: V2, st: &PmiStyle, frame: PmiFrame, bg: PmiBg) -> (V2, V2) {
    let paths = frame_paths(frame, lo, hi);
    let (col, w) = (o.color, o.width);
    let fill = match bg {
        PmiBg::Branco | PmiBg::Recorte => Some([255, 255, 255]),
        PmiBg::Escuro => Some([40, 30, 22]),
        _ => None,
    };
    if let Some(c) = fill {
        o.color = Some(c);
        match paths.iter().find(|p| p.1) {
            Some((pts, _)) => o.fill(pts.clone()),
            None => o.fill(vec![lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]]),
        }
    }
    o.color = st.frame_color.or(col);
    if st.frame_width > 0. {
        o.width = Some(st.frame_width as f64);
    }
    let (mut a, mut b) = (lo, hi);
    for (pts, closed) in paths {
        for p in &pts {
            a = [a[0].min(p[0]), a[1].min(p[1])];
            b = [b[0].max(p[0]), b[1].max(p[1])];
        }
        o.dline(pts, closed, Style::Thin, st.frame_dash);
    }
    o.color = col;
    o.width = w;
    (a, b)
}

/// Bloco de texto com moldura, fundo, justificação, espaçamento, ancoragem, ângulo e espelho.
/// Devolve o retângulo (antes de girar).
fn text_box(o: &mut Out, at: V2, lines: &[String], s: f64, st: &PmiStyle, frame_default: PmiFrame, bg_default: PmiBg) -> (V2, V2) {
    let start = o.items.len();
    let ls = s * 1.5 * if st.line_spacing > 0. { st.line_spacing as f64 } else { 1. };
    let tw = lines.iter().map(|l| text_width(l, s)).fold(0., f64::max);
    let pad = [s * 0.45, s * 0.4];
    let w = (tw + 2. * pad[0]).max(st.frame_fixed as f64);
    let h = s + ls * (lines.len().max(1) - 1) as f64 + 2. * pad[1];
    let (lo, hi) = anchored(at, w, h, st);
    let frame = if st.frame != PmiFrame::Padrao { st.frame } else { frame_default };
    let bg = if st.bg != PmiBg::Padrao { st.bg } else { bg_default };
    let (bl, bh) = frame_box(o, lo, hi, st, frame, bg);
    let tc = o.tcolor;
    if bg == PmiBg::Escuro {
        o.tcolor = Some([255, 255, 255]);
    }
    for (i, l) in lines.iter().enumerate() {
        let y = hi[1] - pad[1] - s - i as f64 * ls;
        let (x, al) = match st.justify {
            1 => ((lo[0] + hi[0]) / 2., Align::Center),
            2 => (hi[0] - pad[0], Align::Right),
            _ => (lo[0] + pad[0], Align::Left),
        };
        o.text([x, y], l.clone(), s, 0., al);
    }
    o.tcolor = tc;
    let c = v2mul(v2add(bl, bh), 0.5);
    o.turn(start, c, st.angle as f64, st.mirror);
    (bl, bh)
}

/// Gira/espelha um ponto como o rótulo (para achar o lado da chamada).
fn turn_pt(p: V2, c: V2, deg: f64, mirror: bool, inverse: bool) -> V2 {
    let (s, co) = (if inverse { -deg } else { deg }).to_radians().sin_cos();
    let mut d = v2sub(p, c);
    if mirror && !inverse {
        d[0] = -d[0];
    }
    let mut r = [d[0] * co - d[1] * s, d[0] * s + d[1] * co];
    if mirror && inverse {
        r[0] = -r[0];
    }
    v2add(c, r)
}

/// Chamada da caixa lo–hi até `tip`: sai do lado voltado para a ponta, com um patamar.
fn leader_box(o: &mut Out, lo: V2, hi: V2, tip: V2, s: f64, st: &PmiStyle, k: usize) {
    o.caixa_texto = Some((lo, hi));
    if st.hide_leader {
        return;
    }
    let c = v2mul(v2add(lo, hi), 0.5);
    let (ang, mir) = (st.angle as f64, st.mirror);
    let a = turn_pt(tip, c, ang, mir, true);
    if a[0] > lo[0] - 0.5 && a[0] < hi[0] + 0.5 && a[1] > lo[1] - 0.5 && a[1] < hi[1] + 0.5 {
        return;
    }
    let d = v2sub(a, c);
    let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
    let land = s * 1.2;
    // B370: lado fixo por ponta (1 esquerda, 2 direita, 3 topo, 4 base), como no PMI; 0 = automático
    let lado = st.leader_side.get(k).copied().unwrap_or(0).min(4);
    let lado = if lado != 0 { lado } else if d[0].abs() * h >= d[1].abs() * w { if d[0] < 0. { 1 } else { 2 } } else if d[1] > 0. { 3 } else { 4 };
    let (att, out) = match lado {
        1 => ([lo[0], c[1]], [-land, 0.]),
        2 => ([hi[0], c[1]], [land, 0.]),
        3 => ([c[0], hi[1]], [0., land * 0.7]),
        _ => ([c[0], lo[1]], [0., -land * 0.7]),
    };
    let att2 = turn_pt(att, c, ang, mir, false);
    let knee = turn_pt(v2add(att, out), c, ang, mir, false);
    let antes = o.arrow_kind;
    o.arrow_kind = ponta_da_chamada(st, k, antes);
    leader_line(o, vec![att2, knee, tip], s, st, true);
    o.arrow_kind = antes;
}

/// Nós da chamada `k` de um balão (B149), do balão para a ponta.
fn nos_da_chamada(n: &Note, k: usize) -> &[V2] {
    n.balao.as_ref().and_then(|b| b.nos.get(k)).map(|v| v.as_slice()).unwrap_or(&[])
}

/// Quantidade escrita ao lado do balão, à direita de `x` (B149).
fn quantidade_do_balao(o: &mut Out, n: &Note, x: f64, s: f64) {
    if let Some(q) = n.balao.as_ref().map(|b| b.quantidade.trim()).filter(|q| !q.is_empty()) {
        o.text([x + s * 0.4, n.pos[1] - s / 2.], q.to_string(), s, 0., Align::Left);
    }
}

/// Como `leader_box`, passando pelos nós da chamada: o lado de saída olha para o primeiro nó.
#[allow(clippy::too_many_arguments)]
fn leader_box_nos(o: &mut Out, lo: V2, hi: V2, tip: V2, nos: &[V2], s: f64, st: &PmiStyle, k: usize) {
    let Some(&primeiro) = nos.first() else { return leader_box(o, lo, hi, tip, s, st, k) };
    o.caixa_texto = Some((lo, hi));
    if st.hide_leader {
        return;
    }
    let c = v2mul(v2add(lo, hi), 0.5);
    let d = v2sub(primeiro, c);
    let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
    let att = if d[0].abs() * h >= d[1].abs() * w { [if d[0] < 0. { lo[0] } else { hi[0] }, c[1]] } else { [c[0], if d[1] > 0. { hi[1] } else { lo[1] }] };
    let mut pts = vec![att];
    pts.extend_from_slice(nos);
    pts.push(tip);
    let antes = o.arrow_kind;
    o.arrow_kind = ponta_da_chamada(st, k, antes);
    leader_line(o, pts, s, st, true);
    o.arrow_kind = antes;
}

/// Ponta da chamada `k`: a própria (B368/B370) ou, em `Padrao`, a do estilo.
fn ponta_da_chamada(st: &PmiStyle, k: usize, estilo: PmiArrow) -> PmiArrow {
    match st.leader_arrow.get(k).copied().unwrap_or_default() {
        PmiArrow::Padrao => estilo,
        a => a,
    }
}

/// Chamada reta da nota até a ponta `k`, com a ponta própria.
fn chamada_reta(o: &mut Out, de: V2, ate: V2, s: f64, st: &PmiStyle, k: usize) {
    let antes = o.arrow_kind;
    o.arrow_kind = ponta_da_chamada(st, k, antes);
    leader_line(o, vec![de, ate], s, st, true);
    o.arrow_kind = antes;
}

/// Linha de chamada com o estilo (cor, espessura, tipo de linha) e a ponta em `pts.last()`.
fn leader_line(o: &mut Out, pts: Vec<V2>, s: f64, st: &PmiStyle, arrow: bool) {
    if st.hide_leader || pts.len() < 2 {
        return;
    }
    let (col, w) = (o.color, o.width);
    o.color = st.leader_color.or(col);
    if st.leader_width > 0. {
        o.width = Some(st.leader_width as f64);
    }
    let n = pts.len();
    let (tip, from) = (pts[n - 1], pts[n - 2]);
    o.dline(pts, false, Style::Thin, st.leader_dash);
    if arrow {
        o.arrow(tip, v2sub(tip, from), s * 0.9);
    }
    o.color = col;
    o.width = w;
}

/// Traços vetoriais (quadro unitário, y para cima) centrados em `c`, de lado `lado`.
fn simbolo_vetorial(o: &mut Out, tracos: &[fenkra_core::gdt::Traco], c: V2, lado: f64) {
    for t in tracos {
        let pts: Vec<V2> = t.pts.iter().map(|q| [c[0] + q[0] * lado, c[1] + q[1] * lado]).collect();
        if t.cheio {
            o.fill(pts);
        } else {
            o.dline(pts, t.fechado, Style::Thin, 0);
        }
    }
}

/// Quadro de controle geométrico (ISO 1101) com o ponto de ancoragem em `at`; devolve a caixa.
/// Símbolos e modificadores saem como traços vetoriais, não como glifos de fonte.
fn fcf(o: &mut Out, at: V2, ch: fenkra_core::pmi::GdtChar, linhas: &[fenkra_core::gdt::FcfLinha], chamada: &str, s: f64, st: &PmiStyle) -> (V2, V2) {
    use fenkra_core::gdt::Parte;
    let start = o.items.len();
    let h = s * 2.;
    let pad = s * 0.5;
    let gap = s * 0.25;
    let w0 = h;
    let mod_w = s * 1.15;
    let pw = |q: &Parte| match q {
        Parte::Texto(t) => text_width(t, s),
        Parte::Mod(m) if m.circulado().is_some() => mod_w,
        Parte::Mod(m) => text_width(&m.texto(), s * 0.9),
    };
    let cw = |c: &Vec<Parte>| (c.iter().map(pw).sum::<f64>() + gap * c.len().saturating_sub(1) as f64 + 2. * pad).max(h * 0.9);
    let row_w: Vec<f64> = linhas.iter().map(|r| r.celulas.iter().map(cw).sum()).collect();
    let total_w = w0 + row_w.iter().cloned().fold(0., f64::max);
    let frame_h = h * linhas.len().max(1) as f64;
    let up = if chamada.is_empty() { 0. } else { s * 1.3 };
    let (lo, hi) = anchored(at, total_w, frame_h + up, st);
    let top0 = hi[1] - up;
    let bg = if st.bg != PmiBg::Padrao { st.bg } else { PmiBg::Nenhum };
    if !chamada.is_empty() {
        o.text([lo[0], hi[1] - s * 0.95], chamada.to_string(), s * 0.9, 0., Align::Left);
    }
    let mut i = 0;
    while i < linhas.len() {
        let mut j = i + 1;
        while j < linhas.len() && linhas[j].sym.is_none() {
            j += 1;
        }
        let sym = linhas[i].sym.unwrap_or(ch);
        let (t, b) = (top0 - h * i as f64, top0 - h * j as f64);
        frame_box(o, [lo[0], b], [lo[0] + w0, t], st, PmiFrame::Caixa, bg);
        simbolo_vetorial(o, &sym.tracado(), [lo[0] + w0 / 2., (t + b) / 2.], h * 0.62);
        i = j;
    }
    for (i, row) in linhas.iter().enumerate() {
        let top = top0 - h * i as f64;
        let x0 = lo[0] + w0;
        frame_box(o, [x0, top - h], [x0 + row_w[i], top], st, PmiFrame::Caixa, bg);
        let mut x = x0;
        for (k, c) in row.celulas.iter().enumerate() {
            let w = cw(c);
            if k > 0 {
                let col = o.color;
                o.color = st.frame_color.or(col);
                o.dline(vec![[x, top], [x, top - h]], false, Style::Thin, st.frame_dash);
                o.color = col;
            }
            let uso = c.iter().map(pw).sum::<f64>() + gap * c.len().saturating_sub(1) as f64;
            let mut qx = x + (w - uso) / 2.;
            for q in c {
                let lw = pw(q);
                match q {
                    Parte::Texto(t) => o.text([qx + lw / 2., top - h / 2. - s / 2.], t.clone(), s, 0., Align::Center),
                    Parte::Mod(m) if m.circulado().is_some() => simbolo_vetorial(o, &m.tracado(), [qx + lw / 2., top - h / 2.], mod_w),
                    Parte::Mod(m) => o.text([qx + lw / 2., top - h / 2. - s * 0.45], m.texto(), s * 0.9, 0., Align::Center),
                }
                qx += lw + gap;
            }
            x += w;
        }
    }
    let c = v2mul(v2add(lo, hi), 0.5);
    o.turn(start, c, st.angle as f64, st.mirror);
    (lo, hi)
}

fn note(o: &mut Out, n: &Note) {
    let s = n.size;
    let st = &n.style;
    match n.kind {
        NoteKind::Text => {
            let lines: Vec<String> = n.text.lines().map(|l| format!("{}{l}{}", st.prefix, st.suffix)).collect();
            let (lo, hi) = text_box(o, n.pos, &lines, s, st, PmiFrame::Nenhuma, PmiBg::Nenhum);
            for (k, t) in crate::setas_nota::pontas(n).into_iter().enumerate() {
                leader_box(o, lo, hi, t, s, st, k);
            }
        }
        NoteKind::Balloon if st.frame != PmiFrame::Padrao || n.balao.as_ref().is_some_and(|b| !b.abaixo.is_empty()) => {
            // balão com outra moldura (quadrado, losango…) ou dividido (texto em cima e embaixo, B149)
            let abaixo = n.balao.as_ref().map(|b| b.abaixo.clone()).unwrap_or_default();
            let (linhas, padrao) = if abaixo.is_empty() { (vec![n.text.clone()], PmiFrame::Circulo) } else { (vec![n.text.clone(), abaixo], PmiFrame::CirculoRiscado) };
            let mut st2 = st.clone();
            st2.justify = 1;
            let (lo, hi) = text_box(o, n.pos, &linhas, s, &st2, padrao, PmiBg::Nenhum);
            quantidade_do_balao(o, n, hi[0], s);
            for (k, t) in crate::setas_nota::pontas(n).into_iter().enumerate() {
                leader_box_nos(o, lo, hi, t, nos_da_chamada(n, k), s, st, k);
            }
        }
        NoteKind::Balloon => {
            // largura fixa (B149): o diâmetro do círculo, para balões do mesmo tamanho
            let r = (s * 1.6).max(text_width(&n.text, s) / 2. + s * 0.5).max(st.frame_fixed as f64 / 2.);
            let col = o.color;
            o.color = st.frame_color.or(col);
            o.dline(circle(n.pos, r), true, Style::Thin, st.frame_dash);
            o.color = col;
            o.text([n.pos[0], n.pos[1] - s / 2.], n.text.clone(), s, 0., Align::Center);
            quantidade_do_balao(o, n, n.pos[0] + r, s);
            for (k, t) in crate::setas_nota::pontas(n).into_iter().enumerate() {
                let nos = nos_da_chamada(n, k);
                let rumo = nos.first().copied().unwrap_or(t);
                let u = v2unit(v2sub(rumo, n.pos));
                let mut pts = vec![v2add(n.pos, v2mul(u, r))];
                pts.extend_from_slice(nos);
                pts.push(t);
                leader_line(o, pts, s, st, false);
                if !st.hide_leader {
                    o.fill(circle(t, 0.6));
                }
            }
        }
        NoteKind::Roughness => {
            let p = n.pos;
            match n.rough.as_ref().filter(|r| !r.basico()) {
                // √ com a barra: valor em cima
                None => {
                    // B149: acabamento em várias linhas: a primeira em cima da barra, as outras embaixo
                    // dela, à direita da perna longa (como as posições a e b da ISO 1302)
                    let h = s * 1.4;
                    let linhas: Vec<&str> = n.text.lines().collect();
                    let primeira = linhas.first().copied().unwrap_or("");
                    let largura = linhas.iter().map(|l| text_width(l, s)).fold(0., f64::max);
                    o.line(vec![[p[0] - h * 0.6, p[1] + h * 0.6], p, [p[0] + h * 0.9, p[1] + h * 1.6], [p[0] + h * 0.9 + largura + 1., p[1] + h * 1.6]], Style::Thin);
                    o.seg([p[0] - h * 0.6, p[1] + h * 0.6], [p[0] + h * 0.35, p[1] + h * 0.6], Style::Thin);
                    o.text([p[0] + h * 0.9 + 0.5, p[1] + h * 1.6 + 0.6], primeira.to_string(), s, 0., Align::Left);
                    for (i, l) in linhas.iter().enumerate().skip(1) {
                        o.text([p[0] + h * 0.9 + 0.5, p[1] + h * 1.6 - 0.6 - s - (i - 1) as f64 * s * 1.5], l.to_string(), s, 0., Align::Left);
                    }
                }

                Some(r) => rough_extended(o, p, &n.text, r, s),
            }
            for (k, t) in crate::setas_nota::pontas(n).into_iter().enumerate() {
                chamada_reta(o, p, t, s, st, k);
            }
        }
        NoteKind::Weld => {
            // símbolo ISO 2553 (sistema A): linha de referência a partir da junção `pos`
            use fenkra_core::pmi::{weld_symbol, WeldExtra, WeldKind, WeldPrim};
            let p = n.pos;
            let prims = match &n.weld {
                Some(w) => weld_symbol(w.kind, &n.text, w.all_around, &w.extra, s),
                None => weld_symbol(WeldKind::Filete, &n.text, false, &WeldExtra::default(), s),
            };
            let m = |q: [f64; 2]| [p[0] + q[0], p[1] + q[1]];
            for pr in prims {
                match pr {
                    WeldPrim::Line(v) => o.line(v.into_iter().map(m).collect(), Style::Thin),
                    WeldPrim::Dashed(v) => o.line(v.into_iter().map(m).collect(), Style::Hidden),
                    WeldPrim::Fill(v) => o.fill(v.into_iter().map(m).collect()),
                    WeldPrim::Text(q, t, al) => o.text(m(q), t, s, 0., if al < 0 { Align::Right } else if al == 0 { Align::Center } else { Align::Left }),
                }
            }
            for (k, t) in crate::setas_nota::pontas(n).into_iter().enumerate() {
                chamada_reta(o, p, t, s, st, k);
            }
        }
        NoteKind::CenterMark => {
            let r = if n.text.trim().is_empty() { 5. } else { n.text.trim().replace(',', ".").parse::<f64>().unwrap_or(5.) };
            let p = n.pos;
            o.seg([p[0] - 1.2, p[1]], [p[0] + 1.2, p[1]], Style::Thin);
            o.seg([p[0], p[1] - 1.2], [p[0], p[1] + 1.2], Style::Thin);
            o.seg([p[0] - r - 2., p[1]], [p[0] - 2., p[1]], Style::Center);
            o.seg([p[0] + 2., p[1]], [p[0] + r + 2., p[1]], Style::Center);
            o.seg([p[0], p[1] - r - 2.], [p[0], p[1] - 2.], Style::Center);
            o.seg([p[0], p[1] + 2.], [p[0], p[1] + r + 2.], Style::Center);
        }
        NoteKind::Gdt => {
            let g = n.gdt.clone().unwrap_or_default();
            let linhas = g.extra.linhas(g.ch, &g.tol, &g.datums);
            let (lo, hi) = fcf(o, n.pos, g.ch, &linhas, &g.extra.chamada(), s, st);
            for (k, t) in crate::setas_nota::pontas(n).into_iter().enumerate() {
                leader_box(o, lo, hi, t, s, st, k);
            }
        }
        NoteKind::Datum => {
            let side = s * 2.;
            let c = [n.pos[0] + st.nudge[0] as f64, n.pos[1] - st.nudge[1] as f64];
            let (lo, hi) = ([c[0] - side / 2., c[1] - side / 2.], [c[0] + side / 2., c[1] + side / 2.]);
            if let Some(t) = n.leader {
                // triângulo cheio apoiado na peça e a haste até o lado mais perto do quadro
                let dir = v2unit(v2sub(c, t));
                let m = [-dir[1], dir[0]];
                let apex = v2add(t, v2mul(dir, s * 0.9));
                let col = o.color;
                o.color = st.leader_color.or(col);
                o.fill(vec![v2add(t, v2mul(m, s * 0.55)), apex, v2sub(t, v2mul(m, s * 0.55))]);
                o.color = col;
                let e = if (apex[0] - c[0]).abs() > (apex[1] - c[1]).abs() {
                    [if apex[0] < c[0] { lo[0] } else { hi[0] }, c[1]]
                } else {
                    [c[0], if apex[1] < c[1] { lo[1] } else { hi[1] }]
                };
                leader_line(o, vec![apex, e], s, st, false);
            }
            let bg = if st.bg != PmiBg::Padrao { st.bg } else { PmiBg::Nenhum };
            frame_box(o, lo, hi, st, PmiFrame::Caixa, bg);
            o.text([c[0], c[1] - s * 0.55], n.text.clone(), s * 1.1, 0., Align::Center);
        }
    }
}

/// Tabela com título e cabeçalho; `pos` = canto superior esquerdo. Devolve o tamanho.
fn table(o: &mut Out, pos: V2, title: &str, headers: &[String], rows: &[Vec<String>], s: f64) -> V2 {
    let ncol = headers.len().max(rows.iter().map(|r| r.len()).max().unwrap_or(0));
    if ncol == 0 {
        return [0., 0.];
    }
    let (w, total) = tabela_larguras(title, headers, rows, s);
    let rh = s * 1.9;
    let nrow = rows.len() + 2;
    let h = rh * nrow as f64;
    o.rect([pos[0], pos[1] - h], [pos[0] + total, pos[1]], Style::Visible);
    for i in 1..nrow {
        let y = pos[1] - rh * i as f64;
        o.seg([pos[0], y], [pos[0] + total, y], if i <= 2 { Style::Visible } else { Style::Thin });
    }
    let mut x = pos[0];
    for (i, cw) in w.iter().enumerate() {
        if i > 0 {
            o.seg([x, pos[1] - rh], [x, pos[1] - h], Style::Thin);
        }
        x += cw;
    }
    o.text([pos[0] + total / 2., pos[1] - rh + rh * 0.3], title.to_string(), s, 0., Align::Center);
    for (ri, r) in std::iter::once(headers).chain(rows.iter().map(|r| r.as_slice())).enumerate() {
        let y = pos[1] - rh * (ri + 2) as f64 + rh * 0.3;
        let mut x = pos[0];
        for (i, c) in r.iter().enumerate() {
            o.text([x + w[i] / 2., y], c.clone(), s, 0., Align::Center);
            x += w[i];
        }
    }
    [total, h]
}

/// Retângulo (folha) de cada objeto, para seleção: une as primitivas do mesmo dono.
pub fn owner_boxes(items: &[Item]) -> Vec<(Id, V2, V2)> {
    let mut out: Vec<(Id, V2, V2)> = vec![];
    for it in items {
        let Some(id) = it.owner else { continue };
        let pts: Vec<V2> = match &it.prim {
            Prim::Line { pts, .. } | Prim::Fill { pts } => pts.clone(),
            Prim::Text { pos, text, size, align, .. } => {
                let w = text_width(text, *size);
                let x0 = match align {
                    Align::Left => pos[0],
                    Align::Center => pos[0] - w / 2.,
                    Align::Right => pos[0] - w,
                };
                vec![[x0, pos[1]], [x0 + w, pos[1] + size]]
            }
        };
        let e = match out.iter_mut().find(|e| e.0 == id) {
            Some(e) => e,
            None => {
                out.push((id, [f64::MAX; 2], [f64::MIN; 2]));
                out.last_mut().unwrap()
            }
        };
        for p in pts {
            e.1 = [e.1[0].min(p[0]), e.1[1].min(p[1])];
            e.2 = [e.2[0].max(p[0]), e.2[1].max(p[1])];
        }
    }
    out
}

/// Cota de inspeção: um oval em volta do texto da cota (o que `dimension` acabou de desenhar).
fn inspecao(o: &mut Out, desde: usize, th: f64) {
    let Some((pos, w, angle)) = o.items[desde..].iter().find_map(|it| match &it.prim {
        Prim::Text { pos, text, size, angle, align } => {
            let w = text_width(text, *size);
            let (s, c) = angle.to_radians().sin_cos();
            // centro do texto ao longo da linha de base
            let desl = match align {
                Align::Left => w / 2.,
                Align::Center => 0.,
                Align::Right => -w / 2.,
            };
            Some(([pos[0] + c * desl, pos[1] + s * desl], w, *angle))
        }
        _ => None,
    }) else {
        return;
    };
    let (rx, ry) = (w / 2. + th * 0.6, th * 0.85);
    let (s, c) = angle.to_radians().sin_cos();
    let centro = [pos[0] - s * th * 0.35, pos[1] + c * th * 0.35];
    let pts: Vec<V2> = (0..=32)
        .map(|i| {
            let t = i as f64 / 32. * std::f64::consts::TAU;
            let (x, y) = (rx * t.cos(), ry * t.sin());
            [centro[0] + x * c - y * s, centro[1] + x * s + y * c]
        })
        .collect();
    o.line(pts, Style::Thin);
}
