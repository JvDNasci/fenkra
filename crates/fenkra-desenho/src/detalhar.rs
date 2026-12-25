// SPDX-License-Identifier: LGPL-2.1-or-later
//! Detalhamento sem interface: de um pedido (formato, escala, vistas, o que anotar) sai a folha
//! pronta, com as vistas em grade (1º diedro: a superior embaixo da frente, a lateral esquerda à
//! direita), cotas gerais e de furos, balões, símbolos de solda e tabelas numa coluna à direita.
//!
//! A folha é refeita inteira a partir do pedido. Assim quem monta em passos (linha de comando, MCP)
//! nunca fica com vista velha ou tabela fora do lugar depois de acrescentar algo.

use crate::baloes::{self, Lado};
use crate::visivel;
use crate::arranjo;
use crate::novo::ESCALAS_AUTO;
use crate::source::{Model, Models};
use crate::{automatico, geometria, layout, ocupacao, solda_cordao, Dim, DimKind, Dir, Drawing, Format, Note, NoteKind, Source, Table, TableKind, TitleStyle, View, ViewKind, V2, V3};
use fenkra_core::Id;
use fenkra_solidos::Status;

/// Vista pedida para a folha.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Vista {
    Frente,
    Superior,
    Lateral,
    Isometrica,
    /// corte pelo meio da frente: `horizontal` corta de lado a lado, senão de cima a baixo
    Corte { horizontal: bool },
    /// chapa desdobrada, com as linhas de dobra
    Planificada,
    /// auxiliar pela aresta inclinada mais comprida da frente (B614)
    Auxiliar,
}

impl Vista {
    /// Casa da grade: (coluna, linha); a linha 0 é a de cima.
    fn casa(self) -> (usize, usize) {
        match self {
            Vista::Frente => (0, 0),
            Vista::Lateral => (1, 0),
            Vista::Superior => (0, 1),
            Vista::Isometrica => (1, 1),
            Vista::Corte { .. } => (2, 0),
            Vista::Planificada => (2, 1),
            Vista::Auxiliar => (2, 1),
        }
    }

    pub fn nome(self) -> &'static str {
        match self {
            Vista::Frente => "frente",
            Vista::Superior => "superior",
            Vista::Lateral => "lateral",
            Vista::Isometrica => "isometrica",
            Vista::Corte { .. } => "corte",
            Vista::Planificada => "planificada",
            Vista::Auxiliar => "auxiliar",
        }
    }
}

/// O que se quer na folha.
#[derive(Clone, Debug, Default)]
pub struct Pedido {
    pub nome: String,
    /// `None`: A3, subindo para A2 ou A1 quando a escala ficaria pequena demais
    pub formato: Option<Format>,
    /// `None`: a maior escala padronizada que cabe
    pub escala: Option<f64>,
    pub norma: TitleStyle,
    pub vistas: Vec<Vista>,
    pub cotas: bool,
    pub solda: bool,
    pub baloes: bool,
    pub tabelas: Vec<TableKind>,
    /// encurta peça comprida (vista interrompida) onde não há detalhe (B614)
    pub interromper: bool,
    /// no lugar das cotas gerais, a frente sai cotada em lote pelas pontas e furos (B614)
    pub cotas_em: Option<crate::lote::Modo>,
}

/// Folha pronta.
pub struct Detalhado {
    pub desenho: Drawing,
    pub escala: f64,
    pub formato: Format,
    pub avisos: Vec<String>,
}

/// Folga em volta da vista na grade (mm): esquerda, direita, baixo, cima.
fn folga(v: Vista, anotada: bool) -> [f64; 4] {
    match v {
        _ if anotada => [18., 30., 12., 14.],
        Vista::Isometrica => [6., 6., 10., 6.],
        _ => [14., 8., 12., 14.],
    }
}

#[derive(Clone, Copy)]
struct Medida {
    vista: Vista,
    lo: V2,
    hi: V2,
    centro: V2,
    /// trecho que a vista interrompida pode tirar (B614)
    vao: Option<(usize, f64, f64)>,
    /// mostra círculos: a tabela de furos vai entrar na folha
    circulos: bool,
}

fn tipo_da_vista(v: Vista, frente: Option<(Id, V2, V2)>) -> Option<ViewKind> {
    Some(match v {
        Vista::Frente => ViewKind::Standard(Dir::Frente),
        Vista::Superior => ViewKind::Standard(Dir::Topo),
        Vista::Lateral => ViewKind::Standard(Dir::Esquerda),
        Vista::Isometrica => ViewKind::Standard(Dir::Iso),
        Vista::Planificada => ViewKind::Flat,
        Vista::Corte { horizontal } => {
            let (mae, lo, hi) = frente?;
            let c = [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.];
            let sobra = 0.08 * (hi[0] - lo[0]).max(hi[1] - lo[1]);
            let (a, b) = if horizontal { ([lo[0] - sobra, c[1]], [hi[0] + sobra, c[1]]) } else { ([c[0], lo[1] - sobra], [c[0], hi[1] + sobra]) };
            ViewKind::Section { parent: mae, a, b, label: "A".into() }
        }
        // nasce da aresta da frente, por `auxiliar`
        Vista::Auxiliar => return None,
    })
}

/// Vista auxiliar pela aresta inclinada mais comprida da frente.
fn auxiliar(d: &mut Drawing, m: &mut Models, frente: Id) -> Option<Id> {
    let p = m.proj(d, frente);
    let (a, b) = crate::vistas::aresta_inclinada(&p)?;
    let v = d.view(frente)?.clone();
    // o cursor fica do lado de fora da peça, visto da aresta
    let meio = [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.];
    let c = [(p.lo[0] + p.hi[0]) / 2., (p.lo[1] + p.hi[1]) / 2.];
    let mut n = [a[1] - b[1], b[0] - a[0]];
    if n[0] * (meio[0] - c[0]) + n[1] * (meio[1] - c[1]) < 0. {
        n = [-n[0], -n[1]];
    }
    // no 1º diedro a vista fica do lado oposto ao de quem olha
    if d.projection == crate::novo::Projecao::Primeiro {
        n = [-n[0], -n[1]];
    }
    let q = crate::layout::to_sheet(&v, &p, meio);
    let l = n[0].hypot(n[1]).max(1e-9);
    crate::vistas::criar_auxiliar(d, m, frente, a, b, [q[0] + n[0] / l * 100., q[1] + n[1] / l * 100.])
}

/// Extensão de cada vista em escala 1, numa cópia descartável do desenho.
fn medir(d: &Drawing, fonte: &Source, m: &mut Models, vistas: &[Vista], avisos: &mut Vec<String>) -> Result<Vec<Medida>, String> {
    let mut rascunho = d.clone();
    // ids altos: o cache de projeções é por id e não pode confundir com as vistas reais
    rascunho.reserve_ids(1 << 41);
    let folha = rascunho.sheets[0].id;
    let frente = rascunho.add_view(folha, fonte.clone(), ViewKind::Standard(Dir::Frente), [0., 0.], 1.);
    let pf = m.proj(&rascunho, frente);
    if let Some(e) = &pf.error {
        return Err(e.clone());
    }
    let mut out = vec![];
    for v in vistas {
        // as duas ocupam a mesma casa da grade
        if *v == Vista::Auxiliar && vistas.contains(&Vista::Planificada) {
            avisos.push("vista auxiliar: fica de fora porque a planificada usa o mesmo lugar".into());
            continue;
        }
        let id = if *v == Vista::Auxiliar {
            match auxiliar(&mut rascunho, m, frente) {
                Some(id) => id,
                None => {
                    avisos.push("vista auxiliar: a frente não tem aresta inclinada".into());
                    continue;
                }
            }
        } else {
            let Some(tipo) = tipo_da_vista(*v, Some((frente, pf.lo, pf.hi))) else { continue };
            rascunho.add_view(folha, fonte.clone(), tipo, [0., 0.], 1.)
        };
        let p = m.proj(&rascunho, id);
        if let Some(e) = &p.error {
            avisos.push(format!("vista {}: {e}", v.nome()));
            continue;
        }
        if p.lines.is_empty() {
            avisos.push(format!("vista {} saiu vazia e ficou de fora", v.nome()));
            continue;
        }
        let interrompe = !matches!(v, Vista::Isometrica | Vista::Planificada | Vista::Auxiliar);
        let circulos = matches!(v, Vista::Frente | Vista::Superior | Vista::Lateral) && automatico::circulos(&p).iter().any(|c| c.1 > 0.2);
        out.push(Medida { vista: *v, lo: p.lo, hi: p.hi, centro: p.center, vao: crate::vistas::maior_vao(&p).filter(|_| interrompe), circulos });
    }
    if out.is_empty() {
        return Err("nenhuma vista com geometria: confira se a peça tem sólido".into());
    }
    Ok(out)
}

/// Larguras e alturas da grade na escala `s`: por coluna `[folga antes, meio desenho, folga depois]`.
struct Grade {
    col: [[f64; 3]; 3],
    lin: [[f64; 3]; 2],
}

impl Grade {
    fn nova(medidas: &[Medida], s: f64, anotada: Option<Vista>, interromper: bool) -> Grade {
        let mut g = Grade { col: [[0.; 3]; 3], lin: [[0.; 3]; 2] };
        for m in medidas {
            let (c, l) = m.vista.casa();
            let f = folga(m.vista, anotada == Some(m.vista));
            let q = m.vao.filter(|_| interromper).and_then(|v| crate::vistas::quebra_no_vao(v, s));
            let menos = crate::vistas::encolhimento(q.as_slice(), s);
            let (w, h) = ((m.hi[0] - m.lo[0] - menos[0]) * s, (m.hi[1] - m.lo[1] - menos[1]) * s);
            g.col[c] = [g.col[c][0].max(f[0]), g.col[c][1].max(w), g.col[c][2].max(f[1])];
            g.lin[l] = [g.lin[l][0].max(f[3]), g.lin[l][1].max(h), g.lin[l][2].max(f[2])];
        }
        g
    }
    fn largura(&self) -> f64 {
        self.col.iter().map(|c| c.iter().sum::<f64>()).sum()
    }
    fn altura(&self) -> f64 {
        self.lin.iter().map(|c| c.iter().sum::<f64>()).sum()
    }
}

/// Área das vistas e das tabelas: dentro da moldura e acima da legenda.
fn area(formato: Format, norma: TitleStyle) -> (V2, V2) {
    let [w, h] = formato.size();
    let legenda = ocupacao::legenda_caixa(norma, [w, h]).1[1];
    ([25., legenda + 6.], [w - 15., h - 15.])
}

/// Texto coberto ou cortado não se troca por chamada mais limpa: pesa mais que qualquer trecho
/// sobre peça.
fn texto_primeiro(custo: f64) -> f64 {
    custo + if custo >= 1000. { 1e5 } else { 0. }
}

/// Distância mínima entre os centros de dois balões (mm): o diâmetro e uma folga.
const BALOES_DISTANTES: f64 = 13.;

/// Texto de cota cortado por linha ou em cima de outro texto (cota curta demais para o número, linha
/// de chamada de outra cota) escorrega ao longo da cota, ou sai com chamada, até ficar livre.
fn soltar_textos(d: &mut Drawing, m: &mut Models) {
    let cotas: Vec<(Id, Id)> = d.dims.iter().filter_map(|x| Some((x.id, d.view(x.view)?.sheet))).collect();
    for (id, folha) in cotas {
        let Some(i) = d.dims.iter().position(|x| x.id == id) else { continue };
        let original = d.dims[i].clone();
        if original.text_pos.is_some() || original.opcoes.ordenada {
            continue;
        }
        let mut itens = geometria::itens_sem_tabelas(d, folha, m);
        // a moldura fica de fora: antes de arrumar, as vistas estão espalhadas e passam por cima dela
        itens.retain(|it| it.owner.is_some_and(|o| o != id));
        let obst = geometria::Obstaculos::de(&itens);
        // só o que estraga o texto desta cota: o que as linhas dela fazem não muda ao mover o texto
        let do_texto = |mut itens: Vec<layout::Item>| {
            let tudo = obst.custo(&itens);
            itens.retain(|it| !matches!(it.prim, layout::Prim::Text { .. }));
            tudo - obst.custo(&itens)
        };
        let antes = do_texto(layout::dim_items(d, &original, m));
        if antes < 1000. {
            continue;
        }
        let mut melhor = (antes, None);
        'busca: for passo in 2..40 {
            let s = passo as f64 * 1.5;
            for desvio in [[-s, 0.], [0., -s], [s, 0.], [0., s], [-s, -s], [s, s], [-s, s], [s, -s]] {
                let mut dm = original.clone();
                dm.text_pos = Some(desvio);
                let custo = do_texto(layout::dim_items(d, &dm, m));
                if custo < melhor.0 {
                    melhor = (custo, Some(desvio));
                    if custo < 1000. {
                        break 'busca;
                    }
                }
            }
        }
        d.dims[i].text_pos = melhor.1;
    }
}

/// Balões dos itens (lista de corte ou de materiais). A ponta cai no ponto visível da própria peça
/// com mais folga, na vista anotada ou, se ela não aparece ali, noutra; o balão vai para o lugar
/// livre mais perto, sem a chamada passar por cima de outra peça.
fn por_baloes(d: &mut Drawing, m: &mut Models, vistas: &[Id], fonte: &Source, avisos: &mut Vec<String>) -> usize {
    let cena = visivel::cena(m, fonte);
    let mut mapas: Vec<(View, crate::source::Proj, visivel::Mapa)> = vec![];
    for id in vistas {
        let Some(v) = d.view(*id).cloned() else { continue };
        let p = m.proj(d, *id);
        let Some(ax) = p.axes else { continue };
        if !visivel::mostra_o_modelo(&v) {
            continue;
        }
        let mapa = visivel::Mapa::novo(&cena, &ax, p.lo, p.hi);
        mapas.push((v, p, mapa));
    }
    for (k, (item, _)) in cena.itens.iter().enumerate() {
        let dono = k as u16 + 2;
        let achado = mapas.iter().find_map(|(v, p, mapa)| Some((v, p, mapa, mapa.melhor(dono, p.axes.as_ref()?, v.scale)?)));
        let Some((v, p, mapa, (q, mundo))) = achado else {
            avisos.push(format!("balão {item}: a peça não aparece em nenhuma vista; o item fica sem balão"));
            continue;
        };
        let ponta = layout::to_sheet(v, p, q);
        let (lo, hi) = layout::view_rect(v, p);
        let nid = d.alloc();
        let modelo = Note { id: nid, sheet: v.sheet, kind: NoteKind::Balloon, leader: Some(ponta), text: item.clone(), view: Some(v.id), anchor3: Some(mundo), size: 3.5, ..Default::default() };
        let obst = geometria::Obstaculos::da_folha(d, v.sheet, m);
        let mut melhor: Option<(f64, Note)> = None;
        for dist in [12., 18., 26., 36., 48., 64.] {
            for k in 0..32 {
                let ang = k as f64 * std::f64::consts::TAU / 32.;
                let mut n = modelo.clone();
                n.pos = [ponta[0] + dist * ang.cos(), ponta[1] + dist * ang.sin()];
                // o balão fica fora do retângulo da vista
                let dentro = (0..2).all(|i| n.pos[i] > lo[i] - 6. && n.pos[i] < hi[i] + 6.);
                let tracos = layout::note_items(d, &n, m);
                let sobre_balao = d.notes.iter().filter(|o| o.sheet == n.sheet && o.kind == NoteKind::Balloon).any(|o| (o.pos[0] - n.pos[0]).hypot(o.pos[1] - n.pos[1]) < BALOES_DISTANTES);
                let nota = texto_primeiro(obst.custo(&tracos)) + mapa.sobre_pecas(v, p, &tracos, ponta, dono) * 250. + if dentro { 400. } else { 0. } + if sobre_balao { 2e5 } else { 0. } + dist;
                if melhor.as_ref().is_none_or(|x| nota < x.0) {
                    melhor = Some((nota, n));
                }
            }
        }
        d.notes.extend(melhor.map(|x| x.1));
    }
    cena.itens.len()
}

/// Um símbolo de solda por cordão, com chamada curta: entre as vistas dadas e as posições em volta
/// da ponta, a que não cobre nada, atravessa menos linhas e fica mais perto.
fn por_solda(d: &mut Drawing, m: &mut Models, vistas: &[Id], fonte: &Source) -> usize {
    let cordoes = match &m.load(fonte).model {
        Model::Part(doc) => fenkra_solidos::weld_beads(doc),
        Model::Asm(_) => vec![],
    };
    let cena = visivel::cena(m, fonte);
    let mut mapas: std::collections::HashMap<Id, visivel::Mapa> = Default::default();
    let mut feitos = 0;
    for cordao in &cordoes {
        let Some(c3) = cordao.caminhos.first() else { continue };
        let (Some(a), Some(b)) = (c3.pts.first(), c3.pts.get(1)) else { continue };
        let meio = [0, 1, 2].map(|i| (a[i] + b[i]) / 2.);
        let nid = d.alloc();
        let mut melhor: Option<(f64, Note)> = None;
        for id in vistas {
            let Some(v) = d.view(*id).cloned() else { continue };
            let p = m.proj(d, *id);
            let Some(ax) = p.axes else { continue };
            let ponta = layout::to_sheet(&v, &p, ax.project(meio));
            let obst = geometria::Obstaculos::da_folha(d, v.sheet, m);
            let mapa = mapas.entry(*id).or_insert_with(|| visivel::Mapa::novo(&cena, &ax, p.lo, p.hi));
            for dist in [7., 10., 14., 20., 28., 38.] {
                for k in 0..32 {
                    let ang = k as f64 * std::f64::consts::TAU / 32.;
                    let pos = [ponta[0] + dist * ang.cos(), ponta[1] + dist * ang.sin()];
                    let mut n = solda_cordao::nota_do_cordao(cordao, nid, v.sheet, pos, Some(ponta), 3.0);
                    n.view = Some(*id);
                    n.anchor3 = Some(meio);
                    let tracos = layout::note_items(d, &n, m);
                    let nota = texto_primeiro(obst.custo(&tracos)) + mapa.sobre_pecas(&v, &p, &tracos, ponta, 0) * 250. + dist;
                    if melhor.as_ref().is_none_or(|x| nota < x.0) {
                        melhor = Some((nota, n));
                    }
                }
            }
        }
        if let Some((_, n)) = melhor {
            d.notes.push(n);
            feitos += 1;
        }
    }
    feitos
}

/// Cotas de posição dos furos a partir da borda esquerda e da de baixo, empilhadas do lado de fora
/// (a cota total passa para o nível de cima) e a chamada de diâmetro onde não cruza nada.
fn cotar_furos(d: &mut Drawing, m: &mut Models) {
    let diametros: Vec<Id> = d.dims.iter().filter(|x| x.kind == DimKind::Diameter && x.pmi.is_none()).map(|x| x.id).collect();
    let Some(vista) = diametros.first().and_then(|i| d.dims.iter().find(|x| x.id == *i)).map(|x| x.view) else { return };
    let Some(v) = d.view(vista).cloned() else { return };
    let p = m.proj(d, vista);
    let Some(ax) = p.axes else { return };
    let circulos: Vec<(V2, f64)> = automatico::circulos(&p).into_iter().filter(|(_, r)| *r > 0.2).collect();
    let vertices = layout::anchor_candidates(&p);
    // canto de cima à esquerda (cotas horizontais, acima) e de baixo à esquerda (verticais, à esquerda)
    let cmp = |a: &V2, b: &V2, k: usize, sinal: f64| a[k].total_cmp(&b[k]).then((sinal * a[1 - k]).total_cmp(&(sinal * b[1 - k])));
    let Some(cima) = vertices.iter().copied().min_by(|a, b| cmp(a, b, 0, -1.)) else { return };
    let Some(baixo) = vertices.iter().copied().min_by(|a, b| cmp(a, b, 1, 1.)) else { return };
    for (kind, k, base) in [(DimKind::Horizontal, 0, cima), (DimKind::Vertical, 1, baixo)] {
        let mut valores: Vec<V2> = circulos.iter().map(|c| c.0).collect();
        // um centro por posição: o mais perto do lado da cota
        valores.sort_by(|a, b| a[k].total_cmp(&b[k]).then_with(|| if k == 0 { b[1].total_cmp(&a[1]) } else { a[0].total_cmp(&b[0]) }));
        valores.dedup_by(|a, b| (a[k] - b[k]).abs() < 0.05);
        valores.retain(|c| (c[k] - base[k]).abs() > 0.05);
        let niveis = valores.len();
        for (i, c) in valores.into_iter().enumerate() {
            let offset = automatico::fora_da_vista(&v, &p, kind, &[base, c], 8. + 7. * i as f64);
            let id = d.alloc();
            d.dims.push(Dim { id, view: vista, kind, anchors: vec![ax.unproject(base), ax.unproject(c)], offset, ..Default::default() });
        }
        let posicoes: Vec<Id> = d.dims.iter().rev().take(niveis).map(|x| x.id).collect();
        for x in d.dims.iter_mut().filter(|x| x.view == vista && x.kind == kind && !posicoes.contains(&x.id)) {
            x.offset += 7. * niveis as f64;
        }
    }
    for id in diametros {
        let Some(i) = d.dims.iter().position(|x| x.id == id) else { continue };
        let original = d.dims.remove(i);
        let (c, borda) = (ax.project(original.anchors[0]), ax.project(original.anchors[1]));
        let r = ((borda[0] - c[0]).powi(2) + (borda[1] - c[1]).powi(2)).sqrt();
        let obst = geometria::Obstaculos::da_folha(d, v.sheet, m);
        let mut melhor: Option<(f64, Dim)> = None;
        for centro in circulos.iter().filter(|x| (x.1 - r).abs() <= r * 0.01 + 1e-3).map(|x| x.0) {
            for offset in [6., 10., 16., 24., 34.] {
                for k in 0..16 {
                    let ang = (k as f64 + 0.5) * std::f64::consts::TAU / 16.;
                    let mut dm = original.clone();
                    dm.anchors = vec![ax.unproject(centro), ax.unproject([centro[0] + r * ang.cos(), centro[1] + r * ang.sin()])];
                    dm.offset = offset;
                    let nota = obst.custo(&layout::dim_items(d, &dm, m)) + offset;
                    if melhor.as_ref().is_none_or(|x| nota < x.0) {
                        melhor = Some((nota, dm));
                    }
                }
            }
        }
        d.dims.push(melhor.map_or(original, |x| x.1));
    }
}

/// Largura e altura na planificada (as cotas gerais do automático não valem para ela).
fn cotar_planificada(d: &mut Drawing, m: &mut Models, id: Id) {
    let p = m.proj(d, id);
    let Some(ax) = p.axes else { return };
    let c = layout::anchor_candidates(&p);
    if c.len() < 2 {
        return;
    }
    for (kind, k) in [(DimKind::Horizontal, 0), (DimKind::Vertical, 1)] {
        let mut o = c.clone();
        o.sort_by(|a, b| a[k].total_cmp(&b[k]).then(a[1 - k].total_cmp(&b[1 - k])));
        let (a, b) = (o[0], o[o.len() - 1]);
        if (b[k] - a[k]).abs() > 1e-6 {
            let nid = d.alloc();
            let offset = d.view(id).map_or(8., |v| automatico::fora_da_vista(v, &p, kind, &[a, b], 8.));
            d.dims.push(Dim { id: nid, view: id, kind, anchors: vec![ax.unproject(a), ax.unproject(b)], offset, ..Default::default() });
        }
    }
}

/// Monta a folha do pedido.
pub fn detalhar(fonte: &Source, m: &mut Models, p: &Pedido) -> Result<Detalhado, String> {
    let _memoria = fenkra_solidos::lembrar_estrutura();
    let mut avisos = vec![];
    {
        let l = m.load(fonte);
        if let Some(e) = &l.error {
            return Err(e.clone());
        }
        if let Model::Part(doc) = &l.model {
            let r = fenkra_solidos::recompute(doc);
            if let Some(f) = doc.features.iter().find(|f| matches!(r.status.get(&f.id), Some(Status::Error(_)))) {
                avisos.push(format!("o comando '{}' está com erro: o desenho sai sem ele", f.name));
            }
        }
    }
    let formatos: Vec<Format> = match p.formato {
        Some(f) => std::iter::once(f).chain(maiores(f).iter().copied()).collect(),
        None => vec![Format::A3, Format::A2, Format::A1],
    };
    let mut base = Drawing::new(if p.nome.is_empty() { "Desenho" } else { &p.nome }, formatos[0]);
    base.title.style = p.norma;
    let medidas = medir(&base, fonte, m, &p.vistas, &mut avisos)?;
    let tem = |v: Vista| medidas.iter().any(|x| x.vista == v);
    // balões e solda vão para a isométrica; sem ela, para a frente
    let anotada = if !(p.baloes || p.solda) {
        None
    } else if tem(Vista::Isometrica) {
        Some(Vista::Isometrica)
    } else {
        Some(medidas[0].vista)
    };

    // tabelas: a medida não depende da escala das vistas
    let mut tabelas = vec![];
    let mut pedidas = p.tabelas.clone();
    // a automática cria a tabela de furos: ela entra na conta do lugar como as pedidas
    if p.cotas && !pedidas.contains(&TableKind::Holes) && medidas.iter().any(|x| x.circulos) && !m.furos(fonte).is_empty() {
        pedidas.push(TableKind::Holes);
    }
    for k in &pedidas {
        let t = Table { id: Id(1 << 42), sheet: base.sheets[0].id, kind: k.clone(), source: fonte.clone(), pos: [0., 0.], level: Default::default(), cfg: Default::default() };
        if m.table(&t, &base).rows.is_empty() {
            avisos.push(format!("{}: nada a listar nesta peça", k.label()));
            continue;
        }
        if let Some((lo, hi)) = layout::tabela_caixa(m, &base, &t, [0., 0.]) {
            tabelas.push((k.clone(), hi[0] - lo[0], hi[1] - lo[1]));
        }
    }
    let largura_tabelas = tabelas.iter().map(|t| t.1).fold(0., f64::max);
    let coluna = if tabelas.is_empty() { 0. } else { largura_tabelas + 6. };

    let trabalho = Trabalho { base: &base, fonte, medidas: &medidas, tabelas: &tabelas, coluna, anotada, pedido: p };
    let reservas: &[Reserva] = if tabelas.is_empty() { &[Reserva::Nada] } else { &[Reserva::Coluna, Reserva::Faixa, Reserva::Nada] };
    let mut melhor: Option<(Folha, Format, f64)> = None;
    for f in &formatos {
        for r in reservas {
            for s in trabalho.escalas(*f, *r) {
                // outra reserva no mesmo formato só interessa se ganhar escala
                if melhor.as_ref().is_some_and(|(_, mf, atual)| *mf == *f && s <= *atual) {
                    break;
                }
                let folha = trabalho.montar(m, *f, s, *r, false);
                if folha.coube {
                    if melhor.as_ref().is_none_or(|(_, _, atual)| s > *atual) {
                        melhor = Some((folha, *f, s));
                    }
                    break;
                }
            }
        }
        // 1:5 em A3 ainda se lê; menor que isso vale subir a folha (a não ser que o formato ou a
        // escala tenham sido pedidos)
        if melhor.as_ref().is_some_and(|x| p.formato.is_some() || p.escala.is_some() || x.2 >= 0.2) {
            break;
        }
    }
    let (folha, formato, escala) = match melhor {
        Some(r) => r,
        None => {
            // nem o maior formato comporta: vai para folhas de continuação, na escala pedida ou na
            // maior em que as vistas cabem
            let f = formatos[formatos.len() - 1];
            let s = trabalho.escalas(f, Reserva::Nada).first().copied().unwrap_or(p.escala.unwrap_or(ESCALAS_AUTO[ESCALAS_AUTO.len() - 1]));
            (trabalho.montar(m, f, s, Reserva::Nada, true), f, s)
        }
    };
    if let Some(pedido) = p.formato.filter(|x| *x != formato) {
        avisos.push(format!("o desenho não cabe em {}: a folha saiu em {}, na escala {}", pedido.label(), formato.label(), crate::scale_text(escala)));
    }
    if !folha.coube {
        avisos.push(format!("as vistas não cabem em {} na escala {}: peça um formato maior ou uma escala menor", formato.label(), crate::scale_text(escala)));
    }
    if folha.desenho.sheets.len() > 1 {
        avisos.push(format!("o desenho continua em {} folhas", folha.desenho.sheets.len()));
    }
    avisos.extend(folha.avisos);
    Ok(Detalhado { desenho: folha.desenho, escala, formato, avisos })
}

/// Formatos maiores que `f`, na mesma família.
fn maiores(f: Format) -> &'static [Format] {
    use Format::*;
    match f {
        A5 => &[A4, A3, A2, A1, A0],
        A4 => &[A3, A2, A1, A0],
        A3 => &[A2, A1, A0],
        A2 => &[A1, A0],
        A1 => &[A0],
        AnsiA => &[AnsiB, AnsiC, AnsiD, AnsiE],
        AnsiB => &[AnsiC, AnsiD, AnsiE],
        AnsiC => &[AnsiD, AnsiE],
        AnsiD => &[AnsiE],
        _ => &[],
    }
}

/// Onde se guarda lugar para as tabelas antes de arrumar as vistas.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reserva {
    Coluna,
    Faixa,
    /// elas se encaixam no que sobrar
    Nada,
}

struct Trabalho<'a> {
    base: &'a Drawing,
    fonte: &'a Source,
    medidas: &'a [Medida],
    tabelas: &'a [(TableKind, f64, f64)],
    coluna: f64,
    anotada: Option<Vista>,
    pedido: &'a Pedido,
}

struct Folha {
    desenho: Drawing,
    avisos: Vec<String>,
    coube: bool,
}

impl Trabalho<'_> {
    /// Área das vistas com a reserva das tabelas.
    fn livre(&self, formato: Format, reserva: Reserva) -> (V2, V2) {
        let (a, b) = area(formato, self.pedido.norma);
        match reserva {
            Reserva::Coluna => (a, [b[0] - self.coluna, b[1]]),
            Reserva::Faixa => (a, [b[0], b[1] - self.tabelas.iter().map(|t| t.2 + 6.).sum::<f64>()]),
            Reserva::Nada => (a, b),
        }
    }

    /// Escalas a tentar, da maior para a menor; a pedida é a única.
    fn escalas(&self, formato: Format, reserva: Reserva) -> Vec<f64> {
        let p = self.pedido;
        if let Some(s) = p.escala {
            return vec![s];
        }
        let (a, b) = self.livre(formato, reserva);
        let comprida = p.interromper && self.medidas.iter().any(|m| m.vao.is_some());
        ESCALAS_AUTO
            .iter()
            .copied()
            .filter(|s| !(comprida && *s > 1.))
            .filter(|s| {
                let g = Grade::nova(self.medidas, *s, self.anotada, p.interromper);
                g.largura() <= b[0] - a[0] && g.altura() <= b[1] - a[1]
            })
            .collect()
    }

    /// Folha completa num formato e numa escala. As vistas entram numa grade folgada, ganham cotas e
    /// anotações e só então são arrumadas pelo tamanho que de fato ocupam.
    fn montar(&self, m: &mut Models, formato: Format, escala: f64, reserva: Reserva, continuar: bool) -> Folha {
        let (p, fonte) = (self.pedido, self.fonte);
        let mut avisos = vec![];
        let mut d = self.base.clone();
        d.sheets[0].format = formato;
        let folha = d.sheets[0].id;
        let (a, b) = area(formato, p.norma);
        let livre = self.livre(formato, reserva);
        let g = Grade::nova(self.medidas, escala, self.anotada, p.interromper);
        let mut ids: Vec<(Vista, Id)> = vec![];
        // a frente primeiro: o corte nasce dela
        let mut ordem = self.medidas.to_vec();
        ordem.sort_by_key(|x| x.vista != Vista::Frente);
        for med in &ordem {
            let (c, l) = med.vista.casa();
            // bem afastadas, para uma não atrapalhar a anotação da outra
            let pos = [a[0] + c as f64 * (g.largura() + 150.), b[1] - l as f64 * (g.altura() + 150.)];
            let mae = ids.iter().find(|x| x.0 == Vista::Frente).map(|x| x.1);
            let tipo = match (med.vista, mae) {
                (Vista::Superior, Some(parent)) => ViewKind::Projected { parent, dir: Dir::Topo },
                (Vista::Lateral, Some(parent)) => ViewKind::Projected { parent, dir: Dir::Esquerda },
                (Vista::Corte { .. }, mae) => {
                    let Some(mae) = mae else {
                        avisos.push("o corte precisa da vista de frente".into());
                        continue;
                    };
                    let pm = m.proj(&d, mae);
                    match tipo_da_vista(med.vista, Some((mae, pm.lo, pm.hi))) {
                        Some(t) => t,
                        None => continue,
                    }
                }
                (Vista::Auxiliar, _) => ViewKind::Standard(Dir::Frente),
                (v, _) => match tipo_da_vista(v, None) {
                    Some(t) => t,
                    None => continue,
                },
            };
            let id = if med.vista == Vista::Auxiliar {
                let Some(id) = mae.and_then(|f| auxiliar(&mut d, m, f)) else { continue };
                if let Some(v) = d.views.iter_mut().find(|v| v.id == id) {
                    v.pos = pos;
                }
                id
            } else {
                d.add_view(folha, fonte.clone(), tipo, pos, escala)
            };
            if let Some(q) = med.vao.filter(|_| p.interromper).and_then(|v| crate::vistas::quebra_no_vao(v, escala)) {
                if let Some(v) = d.views.iter_mut().find(|v| v.id == id) {
                    v.quebras = vec![q];
                }
            }
            ids.push((med.vista, id));
        }

        // as tabelas entram já, para a automática não criar outra; o lugar delas vem no fim
        for (kind, _, _) in self.tabelas {
            let id = d.alloc();
            d.tables.push(Table { id, sheet: folha, kind: kind.clone(), source: fonte.clone(), pos: [a[0], b[1]], level: Default::default(), cfg: Default::default() });
        }

        if p.cotas {
            let r = automatico::completar(&mut d, folha, m);
            avisos.extend(r.avisos);
            if let Some((_, id)) = ids.iter().find(|x| x.0 == Vista::Planificada) {
                cotar_planificada(&mut d, m, *id);
            }
            cotar_furos(&mut d, m);
        }
        if let (Some(modo), Some(frente)) = (p.cotas_em, ids.iter().find(|x| x.0 == Vista::Frente).map(|x| x.1)) {
            cotar_em_lote(&mut d, m, frente, modo);
        }
        soltar_textos(&mut d, m);
        let anotada = self.anotada.and_then(|v| ids.iter().find(|x| x.0 == v));
        // se já não cabe só com as cotas, nem procura lugar para balões e soldas
        if !arrumar(&mut d, m, &ids, self.anotada, livre) && !continuar {
            return Folha { desenho: d, avisos, coube: false };
        }
        if !continuar && !arranjo::colocar_tabelas(m, &mut d.clone(), folha).is_empty() {
            return Folha { desenho: d, avisos, coube: false };
        }
        if let Some((_, id)) = anotada {
            // a anotada primeiro; as outras servem para o que ela esconde
            let todas: Vec<Id> = std::iter::once(*id).chain(ids.iter().map(|x| x.1).filter(|x| x != id)).collect();
            if p.baloes && por_baloes(&mut d, m, &todas, fonte, &mut avisos) == 0 {
                avisos.push("balões: a peça não tem itens (membros estruturais ou componentes) para numerar".into());
            }
            if p.solda {
                let mut vistas = vec![*id];
                vistas.extend(ids.iter().filter(|x| x.0 == Vista::Frente && x.1 != *id).map(|x| x.1));
                if por_solda(&mut d, m, &vistas, fonte) == 0 {
                    avisos.push("solda: a peça não tem cordão de solda".into());
                }
            }
        }
        if continuar {
            let coube = distribuir(&mut d, m, &ids, livre);
            let mut falta = arranjo::colocar_tabelas(m, &mut d, folha);
            falta = arranjo::continuar(m, &mut d, falta);
            for t in d.tables.iter().filter(|t| falta.contains(&t.id)) {
                avisos.push(format!("{}: é mais larga que a folha; use um formato maior ou menos colunas", t.kind.label()));
            }
            let coube = coube && falta.is_empty();
            return Folha { desenho: d, avisos, coube };
        }
        let mut coube = arrumar(&mut d, m, &ids, None, livre);
        // as vistas não passam por cima da legenda nem do símbolo de projeção
        let fixos = arranjo::fixos(&d, &d.sheets[0]);
        if coube && sobre_fixos(&d, m, &fixos) {
            let topo = fixos.iter().map(|x| x.hi[1] + arranjo::VAO).fold(livre.0[1], f64::max);
            coube = arrumar(&mut d, m, &ids, None, ([livre.0[0], topo], livre.1)) && !sobre_fixos(&d, m, &fixos);
        }
        let coube = arranjo::colocar_tabelas(m, &mut d, folha).is_empty() && coube;
        Folha { desenho: d, avisos, coube }
    }
}

/// Alguma vista cruza a legenda ou o símbolo de projeção?
fn sobre_fixos(d: &Drawing, m: &mut Models, fixos: &[arranjo::Bloco]) -> bool {
    let folha = d.sheets[0].id;
    let itens = geometria::itens_sem_tabelas(d, folha, m);
    d.views.iter().filter(|v| v.sheet == folha).any(|v| {
        arranjo::caixa_da_vista(d, m, v.id, &itens).is_some_and(|(lo, hi)| fixos.iter().any(|f| f.cruza(&arranjo::Bloco { folha, tipo: arranjo::Tipo::Vista, dono: Some(v.id), lo, hi })))
    })
}

/// Vistas que não cabem juntas numa folha se repartem por folhas de continuação, na ordem em que
/// foram pedidas. Devolve se cada grupo coube.
fn distribuir(d: &mut Drawing, m: &mut Models, ids: &[(Vista, Id)], area: (V2, V2)) -> bool {
    let mut grupos: Vec<Vec<(Vista, Id)>> = vec![vec![]];
    for x in ids {
        let mut junto = grupos.last().cloned().unwrap_or_default();
        junto.push(*x);
        if junto.len() == 1 || arrumar(&mut d.clone(), m, &junto, None, area) {
            if let Some(g) = grupos.last_mut() {
                *g = junto;
            }
        } else {
            grupos.push(vec![*x]);
        }
    }
    let primeira = d.sheets[0].id;
    let mut coube = true;
    for (i, g) in grupos.iter().enumerate() {
        if i > 0 {
            let nova = d.add_sheet_como(primeira);
            for (_, id) in g {
                if let Some(v) = d.views.iter_mut().find(|v| v.id == *id) {
                    v.sheet = nova;
                }
                for n in d.notes.iter_mut().filter(|n| n.view == Some(*id)) {
                    n.sheet = nova;
                }
            }
        }
        coube &= arrumar(d, m, g, None, area);
    }
    coube
}

/// Frente cotada em lote pelas pontas e furos, no lugar da largura geral; na cadeia a largura total
/// continua, um degrau por fora.
fn cotar_em_lote(d: &mut Drawing, m: &mut Models, frente: Id, modo: crate::lote::Modo) {
    use crate::lote::{self, Modo};
    let gerais: Vec<Id> = d.dims.iter().filter(|x| x.view == frente && x.kind == DimKind::Horizontal).map(|x| x.id).collect();
    let feitas = lote::gerar(d, m, frente, &[], modo, false, 1.);
    if feitas.is_empty() {
        return;
    }
    d.dims.retain(|x| !gerais.contains(&x.id));
    if modo == Modo::Cadeia && feitas.len() > 1 {
        let p = m.proj(d, frente);
        let pontas: Vec<V2> = lote::pontos_da_vista(&p, false).into_iter().filter(|q| (q[0] - p.lo[0]).abs() < 1e-3 || (q[0] - p.hi[0]).abs() < 1e-3).collect();
        let degrau = 2. * d.text_height + 5.;
        for id in lote::gerar(d, m, frente, &pontas, Modo::Base, false, 1.) {
            if let Some(x) = d.dims.iter_mut().find(|x| x.id == id) {
                x.offset += degrau;
            }
        }
    }
}

/// O que sai para cada lado do desenho da vista (cotas, rótulo, balões, soldas): esquerda, direita,
/// baixo, cima, com 1,5 mm de sobra (entre duas vistas ficam pelo menos 3 mm).
fn margens(d: &Drawing, m: &mut Models, id: Id) -> Option<([f64; 4], V2, V2)> {
    let v = d.view(id)?.clone();
    let p = m.proj(d, id);
    let (lo, hi) = (layout::to_sheet(&v, &p, p.lo), layout::to_sheet(&v, &p, p.hi));
    let folha = geometria::itens_sem_tabelas(d, v.sheet, m);
    let (a, b) = arranjo::caixa_da_vista(d, m, id, &folha)?;
    let (a, b) = ([a[0].min(lo[0]), a[1].min(lo[1])], [b[0].max(hi[0]), b[1].max(hi[1])]);
    let f = [lo[0] - a[0] + 1.5, b[0] - hi[0] + 1.5, lo[1] - a[1] + 1.5, b[1] - hi[1] + 1.5];
    Some((f, lo, hi))
}

/// Põe as vistas na grade pelo espaço que ocupam, centrada na área. As anotações vão junto. Devolve
/// se coube.
fn arrumar(d: &mut Drawing, m: &mut Models, ids: &[(Vista, Id)], reservar: Option<Vista>, area: (V2, V2)) -> bool {
    let mut g = Grade { col: [[0.; 3]; 3], lin: [[0.; 3]; 2] };
    let mut vistas = vec![];
    for (vista, id) in ids {
        let Some((mut f, lo, hi)) = margens(d, m, *id) else { continue };
        if reservar == Some(*vista) {
            let minimo = folga(*vista, true);
            for k in 0..4 {
                f[k] = f[k].max(minimo[k]);
            }
        }
        let (c, l) = vista.casa();
        g.col[c] = [g.col[c][0].max(f[0]), g.col[c][1].max(hi[0] - lo[0]), g.col[c][2].max(f[1])];
        g.lin[l] = [g.lin[l][0].max(f[3]), g.lin[l][1].max(hi[1] - lo[1]), g.lin[l][2].max(f[2])];
        vistas.push((*id, c, l, [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.]));
    }
    let (a, b) = area;
    let x0 = a[0] + ((b[0] - a[0] - g.largura()) / 2.).max(0.);
    let y0 = b[1] - ((b[1] - a[1] - g.altura()) / 2.).max(0.);
    for (id, c, l, meio) in vistas {
        let x = x0 + g.col[..c].iter().map(|k| k.iter().sum::<f64>()).sum::<f64>() + g.col[c][0] + g.col[c][1] / 2.;
        let y = y0 - g.lin[..l].iter().map(|k| k.iter().sum::<f64>()).sum::<f64>() - g.lin[l][0] - g.lin[l][1] / 2.;
        let delta = [x - meio[0], y - meio[1]];
        let mover = |q: &mut V2| {
            q[0] += delta[0];
            q[1] += delta[1];
        };
        if let Some(v) = d.views.iter_mut().find(|v| v.id == id) {
            mover(&mut v.pos);
        }
        for n in d.notes.iter_mut().filter(|n| n.view == Some(id)) {
            mover(&mut n.pos);
            if let Some(q) = n.leader.as_mut() {
                mover(q);
            }
        }
    }
    g.largura() <= b[0] - a[0] + 1e-6 && g.altura() <= b[1] - a[1] + 1e-6
}

/// Conferência da folha pronta: texto sobre texto, linha cortando texto (inclui texto que sai da
/// célula) e coisas que saem da folha.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Conferencia {
    pub textos: usize,
    pub sobrepostos: Vec<(String, String)>,
    pub fora: usize,
    /// balões cuja ponta não está sobre o próprio item
    pub baloes_errados: Vec<String>,
    /// itens das listas sem balão numa folha que tem balões (peça que não aparece em nenhuma vista)
    pub sem_balao: Vec<String>,
}

pub fn conferir(d: &Drawing, m: &mut Models) -> Conferencia {
    let _memoria = fenkra_solidos::lembrar_estrutura();
    let mut c = Conferencia::default();
    for sh in &d.sheets {
        let [w, h] = sh.size();
        let itens = layout::sheet(d, sh.id, m);
        c.fora += itens.iter().filter(|it| geometria::pontos(it).iter().any(|q| q[0] < -0.01 || q[1] < -0.01 || q[0] > w + 0.01 || q[1] > h + 0.01)).count();
        let obst = geometria::Obstaculos::de(&itens);
        c.textos += obst.textos.len();
        c.sobrepostos.extend(obst.conflitos());
        conferir_baloes(d, sh.id, m, &mut c);
    }
    c
}

/// A ponta de cada balão tem de cair no que se vê do próprio item naquela vista.
fn conferir_baloes(d: &Drawing, folha: Id, m: &mut Models, c: &mut Conferencia) {
    let baloes: Vec<&Note> = d.notes.iter().filter(|n| n.sheet == folha && n.kind == NoteKind::Balloon).collect();
    let mut cenas: Vec<(Source, visivel::Cena)> = vec![];
    let mut mapas: std::collections::HashMap<Id, visivel::Mapa> = Default::default();
    for n in &baloes {
        let (Some(id), Some(ponta)) = (n.view, n.leader) else { continue };
        let Some(v) = d.view(id) else { continue };
        let p = m.proj(d, id);
        let Some(ax) = p.axes else { continue };
        if !visivel::mostra_o_modelo(v) {
            continue;
        }
        if !cenas.iter().any(|x| x.0 == v.source) {
            cenas.push((v.source.clone(), visivel::cena(m, &v.source)));
        }
        let Some((_, cena)) = cenas.iter().find(|x| x.0 == v.source) else { continue };
        let Some(k) = cena.itens.iter().position(|x| x.0 == n.text) else { continue };
        let mapa = mapas.entry(id).or_insert_with(|| visivel::Mapa::novo(cena, &ax, p.lo, p.hi));
        let q = layout::from_sheet(v, &p, ponta);
        if !mapa.mostra(q, k as u16 + 2) {
            let sob = (mapa.dono(q) as usize).checked_sub(2).and_then(|i| cena.itens.get(i));
            c.baloes_errados.push(format!("balão {}: a ponta está sobre {}", n.text, sob.map_or("outra coisa".into(), |x| format!("o item {}", x.0))));
        }
    }
    for (_, cena) in &cenas {
        c.sem_balao.extend(cena.itens.iter().filter(|x| !baloes.iter().any(|n| n.text == x.0)).map(|x| x.0.clone()));
    }
}
