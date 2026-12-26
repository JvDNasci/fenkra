// SPDX-License-Identifier: LGPL-2.1-or-later
//! B611: corte 3D da vista, ligável a qualquer hora em peça e montagem. Só muda o que se vê.
//!
//! O renderizador já descarta, por pixel, o que está do lado `dot(n, p) > w` do plano (`ViewStyle::secao`).
//! Aqui fica o que falta para parecer um corte: a **tampa**. Para cada corpo, os triângulos da malha
//! que o plano atravessa dão segmentos; numa malha fechada eles formam laços. O preenchimento sai por
//! varredura com a regra par-ímpar (furos e ilhas sem tratamento especial), e a hachura é a mesma
//! varredura em linhas inclinadas. Corpo aberto (superfície) não entra: não tem seção cheia.
//!
//! Também aqui: a máscara que a seleção consulta (o que foi cortado não se pega) e a marca das peças
//! que não cortam (rugosidade + 2 nas faces, vermelho + 2 nas linhas; o sombreador desfaz).

use crate::corte3d_planos::{self, Plano};
use crate::estilo::{contraste, mistura, Rgb};
use crate::render::{LineVertex, MeshVertex};
use fenkra_core::Id;
use glam::{Vec2, Vec3};
use std::cell::RefCell;

/// Recuo da seção para dentro do lado visível, em fração do tamanho do modelo.
pub const FOLGA: f32 = 1e-4;

#[derive(Clone, PartialEq, Debug)]
pub struct Corte3d {
    pub ligado: bool,
    /// normal do plano antes de inverter (o lado que ela aponta some)
    pub normal: Vec3,
    /// posição ao longo de `normal`, em mm; `None` = meio do modelo
    pub pos: Option<f32>,
    pub inverte: bool,
    /// segundo e terceiro planos (ADR 0152)
    pub extras: Vec<Plano>,
    /// só some o que todos os planos cortam
    pub quarto: bool,
    /// plano que o painel edita
    pub ativo: usize,
    /// corpos ou componentes que ficam inteiros
    pub nao_cortam: Vec<Id>,
    /// régua na face cortada
    pub medir: bool,
    pub pontos: Vec<Vec3>,
    /// seções dos planos (uma por corpo atravessado, em cada plano)
    pub secoes: Vec<Secao>,
    /// o que gerou a tampa que está na placa
    pub chave: Option<Chave>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Chave {
    pub cena: u64,
    pub planos: Vec<[u32; 4]>,
    pub quarto: bool,
    pub cores: [Rgb; 2],
}

impl Default for Corte3d {
    fn default() -> Self {
        Corte3d { ligado: false, normal: Vec3::Z, pos: None, inverte: false, extras: vec![], quarto: false, ativo: 0, nao_cortam: vec![], medir: false, pontos: vec![], secoes: vec![], chave: None }
    }
}

/// Seção de um corpo: segmentos no referencial (u, v) do plano.
#[derive(Clone, PartialEq, Debug)]
pub struct Secao {
    pub corpo: Id,
    /// plano que a gerou, na ordem de `Corte3d::lista`
    pub plano: usize,
    pub segs: Vec<[Vec2; 2]>,
    pub area: f32,
}

/// Base ortonormal do plano. Fixa para cada normal, para a hachura não girar ao arrastar.
pub fn base(n: Vec3) -> (Vec3, Vec3) {
    let u = if n.z.abs() > 0.9 { Vec3::X } else { Vec3::Z.cross(n).normalize() };
    let u = (u - n * u.dot(n)).normalize();
    (u, n.cross(u))
}

/// Faixa de posições ao longo de `n` que o modelo ocupa.
pub fn faixa(limites: (Vec3, Vec3), n: Vec3) -> (f32, f32) {
    let (lo, hi) = limites;
    (0..8).fold((f32::MAX, f32::MIN), |(a, b), c| {
        let q = Vec3::new(if c & 1 == 0 { lo.x } else { hi.x }, if c & 2 == 0 { lo.y } else { hi.y }, if c & 4 == 0 { lo.z } else { hi.z });
        (a.min(q.dot(n)), b.max(q.dot(n)))
    })
}

impl Corte3d {
    /// Primeiro plano no formato de `ViewStyle::secao`: normal do lado que some e distância.
    #[cfg(test)]
    pub fn plano(&self, limites: Option<(Vec3, Vec3)>) -> Option<[f32; 4]> {
        self.equacoes(limites).first().copied()
    }

    /// Para guardar no ponto de vista.
    pub fn salvo(&self, limites: Option<(Vec3, Vec3)>) -> Option<fenkra_core::CorteSalvo> {
        let limites = limites.filter(|_| self.ligado)?;
        let mut v = self.lista().iter().map(|p| p.salvo(limites)).collect::<Vec<_>>();
        let p = v.remove(0);
        Some(fenkra_core::CorteSalvo { normal: p.normal, pos: p.pos, inverte: p.inverte, nao_cortam: self.nao_cortam.clone(), mais: v, quarto: self.so_o_canto() })
    }

    pub fn restaurar(&mut self, v: Option<&fenkra_core::CorteSalvo>) {
        self.pontos.clear();
        let Some(v) = v else {
            self.desligar();
            return;
        };
        self.ligado = true;
        let primeiro = fenkra_core::PlanoCorte { normal: v.normal, pos: v.pos, inverte: v.inverte };
        self.ativo = 0;
        self.por_lista(&std::iter::once(&primeiro).chain(&v.mais).map(Plano::de_salvo).collect::<Vec<_>>());
        self.quarto = v.quarto;
        self.nao_cortam = v.nao_cortam.clone();
    }

    pub fn desligar(&mut self) {
        self.ligado = false;
        self.medir = false;
        self.pontos.clear();
        self.secoes.clear();
        publicar(None);
    }

    pub fn area(&self) -> f32 {
        self.secoes.iter().map(|s| s.area).sum()
    }
}

/// Segmentos onde o plano `dot(n, p) = d` atravessa a malha.
pub fn segmentos(posicoes: &[f32], indices: &[u32], n: Vec3, d: f32) -> Vec<[Vec2; 2]> {
    let (u, v) = base(n);
    let mut out = vec![];
    for t in indices.chunks_exact(3) {
        let p = [t[0], t[1], t[2]].map(|i| Vec3::from_slice(&posicoes[i as usize * 3..]));
        let s = p.map(|q| q.dot(n) - d);
        let acima = s.map(|x| x > 0.);
        if acima[0] == acima[1] && acima[1] == acima[2] {
            continue;
        }
        let mut pts = [Vec2::ZERO; 2];
        let mut k = 0;
        for (a, b) in [(0, 1), (1, 2), (2, 0)] {
            if acima[a] != acima[b] {
                let q = p[a].lerp(p[b], s[a] / (s[a] - s[b]));
                pts[k] = Vec2::new(q.dot(u), q.dot(v));
                k += 1;
            }
        }
        out.push(pts);
    }
    out
}

/// Cruzamentos da linha horizontal `y` com os segmentos, em ordem.
fn cruzam(ativos: &[[Vec2; 2]], y: f32) -> Vec<(f32, usize)> {
    let mut x: Vec<(f32, usize)> = ativos
        .iter()
        .enumerate()
        .filter(|(_, [a, b])| (a.y <= y) != (b.y <= y))
        .map(|(i, [a, b])| (a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y), i))
        .collect();
    x.sort_by(|p, q| p.0.total_cmp(&q.0));
    x
}

/// Varre os segmentos de baixo para cima nas alturas `ys` (crescentes) com só os que as alcançam.
fn varrer(segs: &[[Vec2; 2]], ys: &[f32], mut f: impl FnMut(usize, &[[Vec2; 2]])) {
    let mut ordem: Vec<&[Vec2; 2]> = segs.iter().collect();
    ordem.sort_by(|a, b| a[0].y.min(a[1].y).total_cmp(&b[0].y.min(b[1].y)));
    let mut prox = 0;
    let mut ativos: Vec<[Vec2; 2]> = vec![];
    for (k, &y) in ys.iter().enumerate() {
        while prox < ordem.len() && ordem[prox][0].y.min(ordem[prox][1].y) <= y {
            ativos.push(*ordem[prox]);
            prox += 1;
        }
        ativos.retain(|[a, b]| a.y.max(b.y) > y);
        f(k, &ativos);
    }
}

/// Preenche a região par-ímpar em trapézios entre alturas consecutivas dos vértices.
pub fn preencher(segs: &[[Vec2; 2]]) -> Vec<[Vec2; 3]> {
    let mut ys: Vec<f32> = segs.iter().flat_map(|[a, b]| [a.y, b.y]).collect();
    ys.sort_by(f32::total_cmp);
    ys.dedup_by(|a, b| (*a - *b).abs() < 1e-5);
    let meios: Vec<f32> = ys.windows(2).map(|w| (w[0] + w[1]) / 2.).collect();
    let mut out = vec![];
    varrer(segs, &meios, |k, ativos| {
        let (y0, y1) = (ys[k], ys[k + 1]);
        let x = cruzam(ativos, meios[k]);
        let em = |i: usize, y: f32| {
            let [a, b] = ativos[i];
            Vec2::new(a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y), y)
        };
        for par in x.chunks_exact(2) {
            let (e, d) = (par[0].1, par[1].1);
            let q = [em(e, y0), em(d, y0), em(d, y1), em(e, y1)];
            out.push([q[0], q[1], q[2]]);
            out.push([q[0], q[2], q[3]]);
        }
    });
    out
}

pub fn area(tris: &[[Vec2; 3]]) -> f32 {
    tris.iter().map(|[a, b, c]| (*b - *a).perp_dot(*c - *a).abs() / 2.).sum()
}

/// Linhas de hachura a `graus`, a cada `passo` mm, presas à origem do plano.
pub fn hachura(segs: &[[Vec2; 2]], graus: f32, passo: f32) -> Vec<[Vec2; 2]> {
    let giro = Vec2::from_angle(graus.to_radians());
    let volta = Vec2::new(giro.x, -giro.y);
    let r: Vec<[Vec2; 2]> = segs.iter().map(|s| s.map(|p| volta.rotate(p))).collect();
    let (lo, hi) = r.iter().flatten().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
    if r.is_empty() || passo <= 0. || (hi - lo) / passo > 4000. {
        return vec![];
    }
    let ys: Vec<f32> = ((lo / passo).ceil() as i64..=(hi / passo).floor() as i64).map(|k| k as f32 * passo).collect();
    let mut out = vec![];
    varrer(&r, &ys, |k, ativos| {
        for par in cruzam(ativos, ys[k]).chunks_exact(2) {
            out.push([giro.rotate(Vec2::new(par[0].0, ys[k])), giro.rotate(Vec2::new(par[1].0, ys[k]))]);
        }
    });
    out
}

/// O ponto está dentro da região (par-ímpar)?
pub fn contem(segs: &[[Vec2; 2]], p: Vec2) -> bool {
    cruzam(segs, p.y).iter().filter(|(x, _)| *x > p.x).count() % 2 == 1
}

/// Ponto da seção a até `alcance` de `p`: primeiro os vértices, depois o contorno; senão o próprio `p`.
pub fn encaixar(segs: &[[Vec2; 2]], p: Vec2, alcance: f32) -> Vec2 {
    let perto = |it: &mut dyn Iterator<Item = Vec2>| it.map(|q| (q.distance(p), q)).filter(|x| x.0 <= alcance).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1);
    // vértice de verdade é onde o contorno vira; emenda de triângulos no meio de uma reta não conta
    let cantos = segs.iter().flatten().copied().filter(|q| {
        let dirs: Vec<Vec2> = segs.iter().filter_map(|[a, b]| if a.distance(*q) < 1e-3 { Some((*b - *a).normalize_or_zero()) } else if b.distance(*q) < 1e-3 { Some((*a - *b).normalize_or_zero()) } else { None }).collect();
        dirs.iter().any(|a| dirs.iter().any(|b| a.perp_dot(*b).abs() > 0.02))
    });
    let mut cantos = cantos.filter(|q| q.distance(p) <= alcance);
    perto(&mut cantos)
        .or_else(|| {
            perto(&mut segs.iter().map(|[a, b]| {
                let d = *b - *a;
                *a + d * ((p - *a).dot(d) / d.length_squared().max(1e-12)).clamp(0., 1.)
            }))
        })
        .unwrap_or(p)
}

/// Cor do preenchimento (a da peça puxada para o campo do tema) e da hachura (o texto do tema), com
/// contraste de pelo menos 3:1 entre as duas.
pub fn cores(peca: Rgb, texto: Rgb, campo: Rgb) -> (Rgb, Rgb) {
    let mut k = 0.25;
    let mut fundo = mistura(peca, campo, k);
    while contraste(fundo, texto) < 3. && k < 1. {
        k += 0.15;
        fundo = mistura(peca, campo, k.min(1.));
    }
    (fundo, texto)
}

/// Um corpo para a tampa.
pub struct Corpo<'a> {
    pub id: Id,
    pub cor: Rgb,
    pub posicoes: &'a [f32],
    pub indices: &'a [u32],
}

/// Monta as seções e os vértices da tampa (faces e linhas) para o plano `[n, w]`, só dentro dos
/// semiespaços `ficam` (os outros planos do corte).
pub fn tampar(corpos: &[Corpo], plano: [f32; 4], ficam: &[[f32; 4]], tamanho: f32, texto: Rgb, campo: Rgb) -> (Vec<Secao>, Vec<MeshVertex>, Vec<LineVertex>) {
    let n = Vec3::new(plano[0], plano[1], plano[2]);
    let d = plano[3] - tamanho * FOLGA;
    let (u, v) = base(n);
    let mundo = |p: Vec2, sobe: f32| (u * p.x + v * p.y + n * (d + sobe)).to_array();
    let (mut secoes, mut faces, mut linhas) = (vec![], vec![], vec![]);
    let passo = (tamanho / 60.).max(0.05);
    for (i, c) in corpos.iter().enumerate() {
        let segs = corte3d_planos::aparar_por(segmentos(c.posicoes, c.indices, n, d), n, d, ficam);
        if segs.is_empty() {
            continue;
        }
        let tris = preencher(&segs);
        if tris.is_empty() {
            continue;
        }
        let (fundo, tinta) = cores(c.cor, texto, campo);
        let rgb = |c: Rgb, a: f32| crate::estilo::linear(c, a);
        for t in &tris {
            faces.extend(t.iter().map(|p| MeshVertex { pos: mundo(*p, 0.), nrm: n.to_array(), col: rgb(fundo, 1.), mat: [1., 0., 1., 0.] }));
        }
        // peças vizinhas alternam o sentido e o passo, como no desenho técnico
        let graus = [45., 135., 45., 135.][i % 4];
        let traco = passo * [1., 1., 0.65, 1.5][i % 4];
        // as linhas ficam um nada acima da tampa, ainda do lado visível
        let sobe = tamanho * FOLGA * 0.5;
        for s in hachura(&segs, graus, traco).iter().chain(&segs) {
            linhas.extend(s.map(|p| LineVertex { pos: mundo(p, sobe), col: rgb(tinta, 1.) }));
        }
        secoes.push(Secao { corpo: c.id, plano: 0, area: area(&tris), segs });
    }
    (secoes, faces, linhas)
}

// ---------- o que a seleção e a cena consultam (vale no fio da interface)

#[derive(Clone, Default)]
pub struct Mascara {
    pub planos: Vec<[f32; 4]>,
    /// só some o que todos os planos cortam
    pub quarto: bool,
    /// índices dos corpos que não cortam
    pub livres: Vec<usize>,
    /// contorno de todas as tampas, com o plano de cada uma
    pub tampas: Vec<(usize, Vec<[Vec2; 2]>)>,
}

thread_local! {
    static MASCARA: RefCell<Option<Mascara>> = const { RefCell::new(None) };
    static LIVRES: RefCell<Vec<Id>> = const { RefCell::new(Vec::new()) };
}

pub fn publicar(m: Option<Mascara>) {
    MASCARA.with_borrow_mut(|x| *x = m);
}

/// O ponto `p` do corpo `corpo` foi cortado da vista?
pub fn escondido(corpo: usize, p: Vec3) -> bool {
    MASCARA.with_borrow(|m| m.as_ref().is_some_and(|m| !m.livres.contains(&corpo) && corte3d_planos::some(&m.planos, m.quarto, p)))
}

/// Até onde o raio enxerga: a distância da tampa, quando ele entra no modelo por ela.
pub fn barreira(o: Vec3, d: Vec3) -> f32 {
    MASCARA.with_borrow(|m| {
        let Some(m) = m else { return f32::MAX };
        m.planos.iter().enumerate().fold(f32::MAX, |perto, (i, plano)| {
            let n = Vec3::from_slice(&plano[..3]);
            let dn = d.dot(n);
            if dn >= -1e-6 {
                return perto;
            }
            let t = (plano[3] - o.dot(n)) / dn;
            if t <= 0. {
                return perto;
            }
            let (u, v) = base(n);
            let q = o + d * t;
            let q = Vec2::new(q.dot(u), q.dot(v));
            if m.tampas.iter().any(|(k, s)| *k == i && contem(s, q)) { perto.min(t * 1.001 + 0.05) } else { perto }
        })
    })
}

/// Há corte em vigor na vista (o botão fica apertado).
pub fn aberto() -> bool {
    MASCARA.with_borrow(Option::is_some)
}

pub fn nao_corta(id: Id) -> bool {
    LIVRES.with_borrow(|l| l.contains(&id))
}

/// Publicado logo antes de montar a cena, que marca os vértices: a máscara só sai depois, no desenho
/// do quadro, e marcar por ela deixaria a peça cortada na primeira montagem.
pub fn publicar_livres(ids: &[Id]) {
    LIVRES.with_borrow_mut(|l| {
        l.clear();
        l.extend_from_slice(ids);
    });
}

/// Marca os vértices das faces e das arestas de um corpo que não corta.
pub fn marcar(faces: &mut [MeshVertex], arestas: &mut [LineVertex]) {
    faces.iter_mut().for_each(|v| v.mat[0] += 2.);
    arestas.iter_mut().for_each(|v| v.col[0] += 2.);
}

#[cfg(test)]
#[path = "corte3d_testes.rs"]
mod testes;
