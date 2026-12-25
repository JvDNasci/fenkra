// SPDX-License-Identifier: LGPL-2.1-or-later
//! Detalhamento sem interface: de um pedido (formato, escala, vistas, o que anotar) sai a folha
//! pronta, com as vistas em grade (1º diedro: a superior embaixo da frente, a lateral esquerda à
//! direita), cotas gerais e de furos, balões, símbolos de solda e tabelas numa coluna à direita.
//!
//! A folha é refeita inteira a partir do pedido. Assim quem monta em passos (linha de comando, MCP)
//! nunca fica com vista velha ou tabela fora do lugar depois de acrescentar algo.

use crate::baloes::{self, Lado};
use crate::novo::ESCALAS_AUTO;
use crate::source::{Model, Models};
use crate::{automatico, layout, ocupacao, solda_cordao, Dim, DimKind, Dir, Drawing, Format, Note, NoteKind, Source, Table, TableKind, TitleStyle, ViewKind, V2, V3};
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
    })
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
        let Some(tipo) = tipo_da_vista(*v, Some((frente, pf.lo, pf.hi))) else { continue };
        let id = rascunho.add_view(folha, fonte.clone(), tipo, [0., 0.], 1.);
        let p = m.proj(&rascunho, id);
        if let Some(e) = &p.error {
            avisos.push(format!("vista {}: {e}", v.nome()));
            continue;
        }
        if p.lines.is_empty() {
            avisos.push(format!("vista {} saiu vazia e ficou de fora", v.nome()));
            continue;
        }
        out.push(Medida { vista: *v, lo: p.lo, hi: p.hi, centro: p.center });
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
    fn nova(medidas: &[Medida], s: f64, anotada: Option<Vista>) -> Grade {
        let mut g = Grade { col: [[0.; 3]; 3], lin: [[0.; 3]; 2] };
        for m in medidas {
            let (c, l) = m.vista.casa();
            let f = folga(m.vista, anotada == Some(m.vista));
            let (w, h) = ((m.hi[0] - m.lo[0]) * s, (m.hi[1] - m.lo[1]) * s);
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

/// Ponto do mundo sobre a superfície de cada item (para a ponta do balão) e o número dele.
fn itens_com_ponto(m: &mut Models, fonte: &Source) -> Vec<(String, V3)> {
    enum Origem {
        Peca(Vec<(String, V3)>),
        Montagem(Vec<(String, String)>),
    }
    let pasta = m.full(&fonte.path).parent().map(|p| p.to_path_buf());
    let l = m.load(fonte);
    let origem = match &l.model {
        Model::Part(doc) => {
            let itens = fenkra_solidos::structural_members(doc);
            let grupos = fenkra_solidos::group_members(&itens);
            Origem::Peca(
                grupos
                    .iter()
                    .filter_map(|g| {
                        let r = g.members.first()?;
                        let it = itens.iter().find(|i| i.feature == r.feature && i.index == r.index)?;
                        let c = it.shape.mass().center;
                        let (x, z) = (it.frame.x, it.frame.normal);
                        let y = fenkra_kernel::cross(z, x);
                        let mundo = [0, 1, 2].map(|k| it.frame.origin[k] + x[k] * c[0] + y[k] * c[1] + z[k] * c[2]);
                        // o centro de um tubo cai no vazio: encosta na parede mais perto
                        let p = l.shape.as_ref().and_then(|s| s.surface_near(mundo).ok()).map_or(mundo, |q| q.0);
                        Some((g.item.to_string(), p))
                    })
                    .collect(),
            )
        }
        Model::Asm(a) => {
            let mut a = (**a).clone();
            a.assign_items(pasta.as_deref());
            let linhas = fenkra_montagem::bom::bom(&a, pasta.as_deref(), fenkra_montagem::bom::BomLevel::Topo);
            Origem::Montagem(
                linhas
                    .iter()
                    .filter_map(|r| {
                        let no = a.nodes.iter().find(|n| matches!(&n.kind, fenkra_montagem::NodeKind::Part { path } if *path == r.key))?;
                        Some((r.item.clone(), no.name.clone()))
                    })
                    .collect(),
            )
        }
    };
    match origem {
        Origem::Peca(v) => v,
        Origem::Montagem(v) => v
            .into_iter()
            .filter_map(|(item, nome)| {
                let k = l.piece_names.iter().position(|n| *n == nome)?;
                let s = &l.pieces[k];
                let c = s.mass().center;
                Some((item, s.surface_near(c).map_or(c, |q| q.0)))
            })
            .collect(),
    }
}

/// Balões dos itens (lista de corte ou de materiais) em volta da vista `id`.
fn por_baloes(d: &mut Drawing, m: &mut Models, id: Id, fonte: &Source) -> usize {
    let itens = itens_com_ponto(m, fonte);
    let Some(v) = d.view(id).cloned() else { return 0 };
    let p = m.proj(d, id);
    let Some(ax) = p.axes else { return 0 };
    let (lo, hi) = layout::view_rect(&v, &p);
    let pontas: Vec<V2> = itens.iter().map(|(_, q)| layout::to_sheet(&v, &p, ax.project(*q))).collect();
    // metade esquerda e de cima: a direita fica para os símbolos de solda
    let meio = (lo[0] + hi[0]) / 2.;
    let mut posicoes = vec![[0.; 2]; pontas.len()];
    for (lado, escolhe) in [(Lado::Esquerda, true), (Lado::Acima, false)] {
        let idx: Vec<usize> = (0..pontas.len()).filter(|i| (pontas[*i][0] < meio) == escolhe).collect();
        let grupo: Vec<V2> = idx.iter().map(|i| pontas[*i]).collect();
        for (i, pos) in idx.iter().zip(baloes::posicoes(&grupo, lo, hi, lado, 8., 13.)) {
            posicoes[*i] = pos;
        }
    }
    let folha = v.sheet;
    for ((item, q), (ponta, pos)) in itens.iter().zip(pontas.iter().zip(posicoes)) {
        let nid = d.alloc();
        d.notes.push(Note { id: nid, sheet: folha, kind: NoteKind::Balloon, pos, leader: Some(*ponta), text: item.clone(), view: Some(id), anchor3: Some(*q), size: 3.5, ..Default::default() });
    }
    itens.len()
}

/// Um símbolo de solda por cordão, ponta no meio do primeiro caminho, símbolo à direita da vista.
fn por_solda(d: &mut Drawing, m: &mut Models, id: Id, fonte: &Source) -> usize {
    let cordoes = match &m.load(fonte).model {
        Model::Part(doc) => fenkra_solidos::weld_beads(doc),
        Model::Asm(_) => vec![],
    };
    let Some(v) = d.view(id).cloned() else { return 0 };
    let p = m.proj(d, id);
    let Some(ax) = p.axes else { return 0 };
    let (lo, hi) = layout::view_rect(&v, &p);
    let mut pontas: Vec<(usize, V2, V3)> = cordoes
        .iter()
        .enumerate()
        .filter_map(|(k, c)| {
            let c3 = c.caminhos.first()?;
            let (a, b) = (c3.pts.first()?, c3.pts.get(1)?);
            let meio = [0, 1, 2].map(|i| (a[i] + b[i]) / 2.);
            Some((k, layout::to_sheet(&v, &p, ax.project(meio)), meio))
        })
        .collect();
    // de cima para baixo, na ordem das pontas: as chamadas não se cruzam
    pontas.sort_by(|a, b| b.1[1].total_cmp(&a.1[1]));
    let mut y = hi[1];
    for (k, ponta, meio) in &pontas {
        y = y.min(ponta[1] + 4.);
        let nid = d.alloc();
        let mut n = solda_cordao::nota_do_cordao(&cordoes[*k], nid, v.sheet, [hi[0] + 8., y.max(lo[1])], Some(*ponta), 3.0);
        n.view = Some(id);
        n.anchor3 = Some(*meio);
        d.notes.push(n);
        y -= 14.;
    }
    pontas.len()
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
            d.dims.push(Dim { id: nid, view: id, kind, anchors: vec![ax.unproject(a), ax.unproject(b)], offset: 8., ..Default::default() });
        }
    }
}

/// Monta a folha do pedido.
pub fn detalhar(fonte: &Source, m: &mut Models, p: &Pedido) -> Result<Detalhado, String> {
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
    let formatos: Vec<Format> = p.formato.map_or(vec![Format::A3, Format::A2, Format::A1], |f| vec![f]);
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
    for k in &p.tabelas {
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

    let mut escolhida: Option<(Format, f64, bool)> = None;
    for f in &formatos {
        let (a, b) = area(*f, p.norma);
        let (w, h) = (b[0] - a[0] - coluna, b[1] - a[1]);
        let cabe = |s: f64| {
            let g = Grade::nova(&medidas, s, anotada);
            g.largura() <= w && g.altura() <= h
        };
        let s = match p.escala {
            Some(s) => Some(s),
            None => ESCALAS_AUTO.iter().copied().find(|s| cabe(*s)),
        };
        let ok = s.is_some_and(cabe);
        let s = s.unwrap_or(ESCALAS_AUTO[ESCALAS_AUTO.len() - 1]);
        if escolhida.is_none_or(|(_, atual, coube)| (ok && !coube) || s > atual) {
            escolhida = Some((*f, s, ok));
        }
        // 1:5 em A3 ainda se lê; menor que isso vale subir a folha
        if ok && s >= 0.2 {
            escolhida = Some((*f, s, ok));
            break;
        }
    }
    let (formato, escala, coube) = escolhida.ok_or("sem formato de folha")?;
    if !coube {
        avisos.push(format!("as vistas não cabem em {} na escala {}: peça um formato maior ou uma escala menor", formato.label(), crate::scale_text(escala)));
    }

    let mut d = base;
    d.sheets[0].format = formato;
    let folha = d.sheets[0].id;
    let (a, b) = area(formato, p.norma);
    let g = Grade::nova(&medidas, escala, anotada);
    // grade centrada no espaço que sobra à esquerda da coluna de tabelas
    let x0 = a[0] + ((b[0] - a[0] - coluna - g.largura()) / 2.).max(0.);
    let y0 = b[1] - ((b[1] - a[1] - g.altura()) / 2.).max(0.);
    let centro_col = |c: usize| x0 + g.col[..c].iter().map(|k| k.iter().sum::<f64>()).sum::<f64>() + g.col[c][0] + g.col[c][1] / 2.;
    let centro_lin = |l: usize| y0 - g.lin[..l].iter().map(|k| k.iter().sum::<f64>()).sum::<f64>() - g.lin[l][0] - g.lin[l][1] / 2.;
    let mut ids: Vec<(Vista, Id)> = vec![];
    // a frente primeiro: o corte nasce dela
    let mut ordem = medidas.clone();
    ordem.sort_by_key(|x| x.vista != Vista::Frente);
    for med in &ordem {
        let (c, l) = med.vista.casa();
        let meio = [(med.lo[0] + med.hi[0]) / 2., (med.lo[1] + med.hi[1]) / 2.];
        let pos = [centro_col(c) - (meio[0] - med.centro[0]) * escala, centro_lin(l) - (meio[1] - med.centro[1]) * escala];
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
            (v, _) => match tipo_da_vista(v, None) {
                Some(t) => t,
                None => continue,
            },
        };
        let id = d.add_view(folha, fonte.clone(), tipo, pos, escala);
        ids.push((med.vista, id));
    }

    // coluna de tabelas, de cima para baixo
    let mut y = b[1];
    for (kind, w, h) in &tabelas {
        let id = d.alloc();
        let pos = [b[0] - w, y];
        if y - h < a[1] - 1e-6 {
            avisos.push(format!("{}: não coube na coluna de tabelas; use um formato maior", kind.label()));
        }
        d.tables.push(Table { id, sheet: folha, kind: kind.clone(), source: fonte.clone(), pos, level: Default::default(), cfg: Default::default() });
        y -= h + 6.;
    }

    if p.cotas {
        let r = automatico::completar(&mut d, folha, m);
        avisos.extend(r.avisos);
        if let Some((_, id)) = ids.iter().find(|x| x.0 == Vista::Planificada) {
            cotar_planificada(&mut d, m, *id);
        }
    }
    if let Some(v) = anotada {
        if let Some((_, id)) = ids.iter().find(|x| x.0 == v) {
            if p.baloes && por_baloes(&mut d, m, *id, fonte) == 0 {
                avisos.push("balões: a peça não tem itens (membros estruturais ou componentes) para numerar".into());
            }
            if p.solda && por_solda(&mut d, m, *id, fonte) == 0 {
                avisos.push("solda: a peça não tem cordão de solda".into());
            }
        }
    }
    Ok(Detalhado { desenho: d, escala, formato, avisos })
}

/// Conferência da folha pronta: textos que se cobrem e coisas que saem da moldura.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Conferencia {
    pub textos: usize,
    pub sobrepostos: Vec<(String, String)>,
    pub fora: usize,
}

pub fn conferir(d: &Drawing, m: &mut Models) -> Conferencia {
    let mut c = Conferencia::default();
    for sh in &d.sheets {
        let [w, h] = sh.size();
        let mut caixas: Vec<(String, V2, V2)> = vec![];
        for it in layout::sheet(d, sh.id, m) {
            match &it.prim {
                layout::Prim::Text { pos, text, size, angle, align } => {
                    let largura = text.chars().count() as f64 * size * 0.55;
                    let ini = match align {
                        layout::Align::Left => 0.,
                        layout::Align::Center => -largura / 2.,
                        layout::Align::Right => -largura,
                    };
                    let (s, co) = angle.to_radians().sin_cos();
                    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
                    for (dx, dy) in [(ini, 0.), (ini + largura, 0.), (ini, size * 0.9), (ini + largura, size * 0.9)] {
                        let q = [pos[0] + dx * co - dy * s, pos[1] + dx * s + dy * co];
                        for k in 0..2 {
                            lo[k] = lo[k].min(q[k]);
                            hi[k] = hi[k].max(q[k]);
                        }
                    }
                    if lo[0] < 0. || lo[1] < 0. || hi[0] > w || hi[1] > h {
                        c.fora += 1;
                    }
                    if !text.trim().is_empty() {
                        caixas.push((text.clone(), lo, hi));
                    }
                }
                layout::Prim::Line { pts, .. } | layout::Prim::Fill { pts } => {
                    if pts.iter().any(|q| q[0] < -0.01 || q[1] < -0.01 || q[0] > w + 0.01 || q[1] > h + 0.01) {
                        c.fora += 1;
                    }
                }
            }
        }
        c.textos += caixas.len();
        for i in 0..caixas.len() {
            for j in i + 1..caixas.len() {
                let (a, b) = (&caixas[i], &caixas[j]);
                // encostar não é cobrir: exige 0,4 mm de invasão nos dois eixos
                if (0..2).all(|k| a.2[k].min(b.2[k]) - a.1[k].max(b.1[k]) > 0.4) {
                    c.sobrepostos.push((a.0.clone(), b.0.clone()));
                }
            }
        }
    }
    c
}
