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
use crate::carimbo::{self, Confianca, Origem};
use crate::modelo_folha::ModeloFolha;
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
/// Cota entre dois pontos escolhidos por objeto (ver `pontos`).
#[derive(Clone, Debug, PartialEq)]
pub struct CotaEntre {
    pub de: String,
    pub para: String,
    pub tipo: DimKind,
    /// `None`: a superior, se houver; senão a primeira vista
    pub vista: Option<Vista>,
}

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
    /// cotas pedidas entre pontos do modelo (planta de bases, eixo a eixo)
    pub entre: Vec<CotaEntre>,
    /// carimbo ou folha importados (B602): a folha usa o formato, as margens e o carimbo dele
    pub modelo: Option<ModeloFolha>,
    /// valores para os campos do carimbo, pelo nome que o campo tem nele
    pub campos: Vec<(String, String)>,
}

/// Folha pronta.
pub struct Detalhado {
    pub desenho: Drawing,
    pub escala: f64,
    pub formato: Format,
    pub avisos: Vec<String>,
    /// campos do carimbo que ficaram sem valor
    pub pendencias: Vec<String>,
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

/// Área das vistas e das tabelas: dentro da moldura e acima da legenda. Com carimbo importado, o
/// maior dos dois retângulos que sobram: acima dele ou à esquerda dele (carimbo em coluna).
fn area(formato: Format, norma: TitleStyle, modelo: Option<&ModeloFolha>) -> (V2, V2) {
    if let Some(m) = modelo {
        let folha = m.tamanho();
        let (a, b) = m.moldura(folha);
        let (a, b) = ([a[0] + 5., a[1] + 5.], [b[0] - 5., b[1] - 5.]);
        let (lo, hi) = m.caixa_do_bloco(folha);
        if hi[0] - lo[0] <= 0. || hi[1] - lo[1] <= 0. {
            return (a, b);
        }
        let acima = ([a[0], (hi[1] + 6.).max(a[1])], b);
        let esquerda = (a, [(lo[0] - 6.).min(b[0]), b[1]]);
        let tamanho = |r: (V2, V2)| (r.1[0] - r.0[0]).max(0.) * (r.1[1] - r.0[1]).max(0.);
        return if tamanho(esquerda) > tamanho(acima) { esquerda } else { acima };
    }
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
/// com mais folga, na vista anotada ou, se ela não aparece ali, noutra; os balões de cada vista são
/// distribuídos em volta dela sem chamadas cruzadas.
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
    let mut por_vista: Vec<Vec<Note>> = vec![vec![]; mapas.len()];
    for (k, (item, _)) in cena.itens.iter().enumerate() {
        let dono = k as u16 + 2;
        let achado = mapas.iter().enumerate().find_map(|(i, (v, p, mapa))| Some((i, v, p, mapa.melhor(dono, p.axes.as_ref()?, v.scale)?)));
        let Some((i, v, p, (q, mundo))) = achado else {
            avisos.push(format!("balão {item}: a peça não aparece em nenhuma vista; o item fica sem balão"));
            continue;
        };
        let ponta = layout::to_sheet(v, p, q);
        let nid = d.alloc();
        por_vista[i].push(Note { id: nid, sheet: v.sheet, kind: NoteKind::Balloon, leader: Some(ponta), pos: ponta, text: item.clone(), view: Some(v.id), anchor3: Some(mundo), size: 3.5, ..Default::default() });
    }
    for ((v, p, _), baloes) in mapas.iter().zip(por_vista) {
        if !baloes.is_empty() {
            distribuir_baloes(d, m, v, p, baloes);
        }
    }
    cena.itens.len()
}

/// Peso de um defeito (cruzamento, chamada por cima de balão ou texto): nenhum comprimento paga.
const DEFEITO: f64 = 1e5;

/// Lugares em volta da vista, em linhas e colunas, e a troca de lugares até não sobrar chamada
/// cruzada nem passando por balão ou texto. Trocar o par que se cruza sempre encurta as chamadas, por
/// isso a busca termina sem cruzamento.
fn distribuir_baloes(d: &mut Drawing, m: &mut Models, v: &View, p: &crate::source::Proj, baloes: Vec<Note>) {
    let folha = geometria::itens_sem_tabelas(d, v.sheet, m);
    let itens = arranjo::itens_da_vista(d, m, v.id, &folha);
    let (mut lo, mut hi) = layout::view_rect(v, p);
    if let Some((a, b)) = arranjo::envolve(itens.iter(), Some((lo, hi))) {
        (lo, hi) = (a, b);
    }
    let textos: Vec<(V2, V2)> = itens.iter().filter(|i| matches!(i.prim, layout::Prim::Text { .. })).filter_map(|i| arranjo::envolve(std::iter::once(i), None)).collect();
    // metade da largura e da altura do maior balão
    let (mut rx, mut ry) = (5.6f64, 5.6f64);
    for n in &baloes {
        let mut so = n.clone();
        // solto da vista: preso a ela, a chamada seguiria o modelo e entraria na medida
        (so.leader, so.view, so.anchor3) = (None, None, None);
        so.pos = [0., 0.];
        if let Some((a, b)) = arranjo::envolve(layout::note_items(d, &so, m).iter(), None) {
            (rx, ry) = (rx.max(b[0]).max(-a[0]), ry.max(b[1]).max(-a[1]));
        }
    }
    let r = rx.max(ry);
    let passo = 2. * r + 2.;
    let mut lugares: Vec<(V2, f64)> = vec![];
    for anel in 0..8 {
        if anel >= 5 && lugares.len() >= 4 * baloes.len() {
            break;
        }
        let g = r + 3. + anel as f64 * (passo + 1.);
        let (x0, x1, y0, y1) = (lo[0] - g, hi[0] + g, lo[1] - g, hi[1] + g);
        let (nx, ny) = (((x1 - x0) / passo).floor().max(1.), ((y1 - y0) / passo).floor().max(1.));
        let custo = anel as f64 * 30.;
        for i in 0..=nx as usize {
            let x = x0 + (x1 - x0) * i as f64 / nx;
            lugares.extend([([x, y1], custo), ([x, y0], custo)]);
        }
        for i in 1..ny as usize {
            let y = y0 + (y1 - y0) * i as f64 / ny;
            lugares.extend([([x0, y], custo), ([x1, y], custo)]);
        }
    }
    let pontas: Vec<V2> = baloes.iter().map(|n| n.pos).collect();
    let dist = |a: V2, b: V2| (a[0] - b[0]).hypot(a[1] - b[1]);
    let corta_texto = |a: V2, b: V2, t: &(V2, V2)| {
        let q = [[t.0[0], t.0[1]], [t.1[0], t.0[1]], [t.1[0], t.1[1]], [t.0[0], t.1[1]]];
        (0..4).any(|k| layout::distancia_entre((a, b), (q[k], q[(k + 1) % 4])) < 0.5)
    };
    // o que um balão custa sozinho no lugar `s`
    let so: Vec<Vec<f64>> = pontas
        .iter()
        .map(|t| {
            lugares
                .iter()
                .map(|(q, anel)| {
                    let coberto = textos.iter().filter(|x| q[0] + r > x.0[0] && q[0] - r < x.1[0] && q[1] + r > x.0[1] && q[1] - r < x.1[1]).count();
                    let cortados = textos.iter().filter(|x| corta_texto(*q, *t, x)).count();
                    dist(*q, *t) + anel + DEFEITO * (coberto + cortados) as f64
                })
                .collect()
        })
        .collect();
    let par = |i: usize, a: usize, j: usize, b: usize| {
        let (qa, qb, ta, tb) = (lugares[a].0, lugares[b].0, pontas[i], pontas[j]);
        if dist(qa, qb) < passo - 0.5 {
            return 2. * DEFEITO;
        }
        let ponto_na_chamada = |c: V2, x: V2, y: V2| layout::distancia_entre((c, c), (x, y)) < r + 0.5;
        let mut n = 0;
        n += (layout::distancia_entre((qa, ta), (qb, tb)) < 0.2) as u32;
        n += ponto_na_chamada(qb, qa, ta) as u32;
        n += ponto_na_chamada(qa, qb, tb) as u32;
        DEFEITO * n as f64
    };
    // começo: cada um no lugar livre mais barato
    let mut onde: Vec<usize> = vec![];
    for i in 0..pontas.len() {
        let custo = |s: usize, onde: &[usize]| so[i][s] + onde.iter().enumerate().map(|(j, b)| par(i, s, j, *b)).sum::<f64>();
        let s = (0..lugares.len()).filter(|s| !onde.contains(s)).min_by(|a, b| custo(*a, &onde).total_cmp(&custo(*b, &onde))).unwrap_or(0);
        onde.push(s);
    }
    let descer = |onde: &mut Vec<usize>| {
        for _ in 0..60 {
            let mut mudou = false;
            for i in 0..pontas.len() {
                // mudar para um lugar vazio
                for s in 0..lugares.len() {
                    if onde.contains(&s) {
                        continue;
                    }
                    let delta = so[i][s] - so[i][onde[i]] + (0..pontas.len()).filter(|j| *j != i).map(|j| par(i, s, j, onde[j]) - par(i, onde[i], j, onde[j])).sum::<f64>();
                    if delta < -1e-6 {
                        onde[i] = s;
                        mudou = true;
                    }
                }
                // trocar com outro
                for j in i + 1..pontas.len() {
                    let (a, b) = (onde[i], onde[j]);
                    let outros = |x: usize, y: usize| (0..pontas.len()).filter(|k| *k != i && *k != j).map(|k| par(i, x, k, onde[k]) + par(j, y, k, onde[k])).sum::<f64>();
                    let delta = so[i][b] + so[j][a] + par(i, b, j, a) + outros(b, a) - so[i][a] - so[j][b] - par(i, a, j, b) - outros(a, b);
                    if delta < -1e-6 {
                        onde.swap(i, j);
                        mudou = true;
                    }
                }
            }
            if !mudou {
                break;
            }
        }
    };
    let total = |onde: &[usize]| -> f64 { (0..pontas.len()).map(|i| so[i][onde[i]] + (i + 1..pontas.len()).map(|j| par(i, onde[i], j, onde[j])).sum::<f64>()).sum() };
    descer(&mut onde);
    let mut melhor = (total(&onde), onde.clone());
    // defeito que troca e mudança de um não desfazem: sacode os envolvidos e desce de novo
    let mut semente = 1u64;
    let mut sorteio = |n: usize| {
        semente = semente.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (semente >> 33) as usize % n.max(1)
    };
    for _ in 0..200 {
        if melhor.0 < DEFEITO {
            break;
        }
        let mut tentativa = melhor.1.clone();
        let ruins: Vec<usize> = (0..pontas.len()).filter(|&i| so[i][tentativa[i]] >= DEFEITO || (0..pontas.len()).any(|j| j != i && par(i, tentativa[i], j, tentativa[j]) > 0.)).collect();
        for k in 0..3 {
            let i = if k == 0 && !ruins.is_empty() { ruins[sorteio(ruins.len())] } else { sorteio(pontas.len()) };
            let s = sorteio(lugares.len());
            match tentativa.iter().position(|x| *x == s) {
                Some(j) => tentativa.swap(i, j),
                None => tentativa[i] = s,
            }
        }
        descer(&mut tentativa);
        let t = total(&tentativa);
        if t < melhor.0 {
            melhor = (t, tentativa);
        }
    }
    let onde = melhor.1;
    for (mut n, s) in baloes.into_iter().zip(onde) {
        n.pos = lugares[s].0;
        d.notes.push(n);
    }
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
    let mut modelo = p.modelo.clone();
    let mut propriedades = vec![];
    preencher_carimbo(modelo.as_mut(), &p.campos, &mut propriedades)?;
    let formatos = formatos_possiveis(modelo.as_ref(), p.formato)?;
    let mut base = Drawing::new(if p.nome.is_empty() { "Desenho" } else { &p.nome }, formatos[0]);
    base.title.style = p.norma;
    base.propriedades = propriedades;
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
        tabelas.push(k.clone());
    }

    // identificador errado para tudo, com o motivo, antes de arrumar folha
    let mut entre = vec![];
    for (i, c) in p.entre.iter().enumerate() {
        let erro = |e: String| format!("cota {}: {e}", i + 1);
        let vista = c.vista.or_else(|| p.vistas.iter().copied().find(|v| *v == Vista::Superior)).unwrap_or(medidas[0].vista);
        if !medidas.iter().any(|x| x.vista == vista) {
            return Err(erro("a vista pedida não está na folha".into()));
        }
        let ix = crate::pontos::indice(m, fonte).map_err(erro)?;
        entre.push((vista, c.tipo, ix.ler(&c.de).map_err(erro)?, ix.ler(&c.para).map_err(erro)?));
    }

    let trabalho = Trabalho { base: &base, fonte, medidas: &medidas, tabelas: &tabelas, entre: &entre, anotada, pedido: p, modelo: modelo.as_ref() };
    let mut melhor: Option<(Folha, Format, f64)> = None;
    for f in &formatos {
        'escalas: for s in trabalho.escalas(*f) {
            // um formato maior só interessa se ganhar escala
            if melhor.as_ref().is_some_and(|(_, _, atual)| s <= *atual) {
                break;
            }
            for variante in trabalho.variantes(s) {
                for alinha in [Alinha::Centro, Alinha::CimaEsquerda, Alinha::BaixoEsquerda] {
                    let folha = trabalho.montar(m, *f, s, alinha, variante, false);
                    if folha.coube {
                        melhor = Some((folha, *f, s));
                        break 'escalas;
                    }
                }
            }
        }
        // 1:5 em A3 ainda se lê; menor que isso vale subir a folha (a não ser que a escala tenha
        // sido pedida)
        if melhor.as_ref().is_some_and(|x| p.escala.is_some() || x.2 >= 0.2) {
            break;
        }
    }
    let (folha, formato, escala) = match melhor {
        Some(r) => r,
        None => {
            // não cabe numa folha só: continuação, na escala pedida ou na maior em que as vistas cabem
            let f = formatos[formatos.len() - 1];
            let mut escalas = trabalho.escalas(f);
            if escalas.is_empty() {
                escalas.push(p.escala.unwrap_or(ESCALAS_AUTO[ESCALAS_AUTO.len() - 1]));
            }
            let mut ultima = None;
            for s in escalas {
                let folha = trabalho.montar(m, f, s, Alinha::Centro, Variante { isometrica: s, soltas_antes: false }, true);
                let coube = folha.coube;
                ultima = Some((folha, f, s));
                if coube {
                    break;
                }
            }
            ultima.ok_or("nenhuma escala serve para esta folha")?
        }
    };
    if p.formato.is_some() {
        if folha.desenho.sheets.len() > 1 {
            let onde = if p.escala.is_some() { format!("na escala {}", crate::scale_text(escala)) } else { "em nenhuma escala".into() };
            avisos.push(format!("o desenho não cabe numa folha {} {onde}: o formato pedido foi mantido e abriu folha de continuação ({} folhas, escala {})", formato.label(), folha.desenho.sheets.len(), crate::scale_text(escala)));
        } else if p.escala.is_none() && trabalho.escalas(formato).first().is_some_and(|s| *s > escala) {
            avisos.push(format!("escala reduzida para {} para caber em {}, o formato pedido", crate::scale_text(escala), formato.label()));
        }
    } else if folha.desenho.sheets.len() > 1 {
        avisos.push(format!("o desenho continua em {} folhas", folha.desenho.sheets.len()));
    }
    if !folha.coube {
        avisos.push(format!("as vistas não cabem em {} na escala {}: peça um formato maior ou uma escala menor", formato.label(), crate::scale_text(escala)));
    }
    avisos.extend(folha.avisos);
    avisos.dedup();
    let mut desenho = folha.desenho;
    let pendencias = pendencias_do_carimbo(&mut desenho, m);
    Ok(Detalhado { desenho, escala, formato, avisos, pendencias })
}

/// Folha inteira importada ou modelo da biblioteca: o formato é o do arquivo. Só o carimbo solto
/// acompanha o formato da folha.
fn formato_preso(m: &ModeloFolha) -> bool {
    m.arte.as_ref().is_none_or(|a| a.inteira)
}

/// O modelo numa folha do formato dado.
fn no_formato(m: &ModeloFolha, formato: Format) -> ModeloFolha {
    let mut m = m.clone();
    if !formato_preso(&m) && m.formato != formato {
        m.formato = formato;
        m.retrato = false;
    }
    m
}

/// Formatos a tentar. O pedido é fixo; só o automático cresce.
fn formatos_possiveis(modelo: Option<&ModeloFolha>, pedido: Option<Format>) -> Result<Vec<Format>, String> {
    let automaticos = || vec![Format::A3, Format::A2, Format::A1];
    let Some(m) = modelo else { return Ok(pedido.map_or_else(automaticos, |f| vec![f])) };
    if formato_preso(m) {
        if pedido.is_some_and(|f| f != m.formato) {
            return Err(format!("a folha importada é {}: tire o `formato` ou importe só o carimbo", m.formato.label()));
        }
        return Ok(vec![m.formato]);
    }
    let (w, h) = m.arte.as_ref().map_or((0., 0.), |a| (a.largura, a.altura));
    let cabe = |f: &Format| {
        let s = f.size();
        w <= s[0] - m.margens.esquerda - m.margens.direita && h <= s[1] - m.margens.cima - m.margens.baixo
    };
    let formatos: Vec<Format> = pedido.map_or_else(automaticos, |f| vec![f]).into_iter().filter(cabe).collect();
    if formatos.is_empty() {
        return Err(format!("o carimbo de {w:.0} x {h:.0} mm não cabe na folha: peça um formato maior"));
    }
    Ok(formatos)
}

/// Liga os campos reconhecidos do carimbo (nesta chamada não há tela de conferência) e põe os
/// valores informados pelo nome do campo.
fn preencher_carimbo(modelo: Option<&mut ModeloFolha>, campos: &[(String, String)], propriedades: &mut Vec<(String, String)>) -> Result<(), String> {
    let Some(modelo) = modelo else {
        return if campos.is_empty() { Ok(()) } else { Err("`campos` preenche um carimbo importado: informe também o `carimbo`".into()) };
    };
    let Some(arte) = modelo.arte.as_mut() else {
        let usados = modelo.bloco.campos();
        for (nome, valor) in campos {
            let chave = layout::chave_de_campo(nome);
            if !usados.contains(&chave) {
                return Err(format!("o carimbo não tem o campo '{nome}'; ele tem: {}", usados.join(", ")));
            }
            propriedades.push((chave, valor.clone()));
        }
        return Ok(());
    };
    arte.ligar(Confianca::Media);
    // a marca `{{x}}` foi posta de propósito: liga mesmo que o nome seja uma propriedade própria
    arte.campos.iter_mut().filter(|c| c.origem == Origem::Marca).for_each(|c| c.ligado = true);
    for (nome, valor) in campos {
        let (nome_limpo, chave) = (carimbo::normalizar(nome), format!("{{{}}}", layout::chave_de_campo(nome)));
        let mut achou = false;
        for c in &mut arte.campos {
            if carimbo::normalizar(c.nome().trim_matches(['{', '}'])) == nome_limpo || c.propriedade == chave {
                c.propriedade = valor.clone();
                c.ligado = true;
                achou = true;
            }
        }
        if !achou {
            let ha: Vec<String> = arte.campos.iter().map(|c| c.nome()).filter(|n| !n.is_empty()).collect();
            return Err(format!("o carimbo não tem o campo '{nome}'; ele tem: {}", ha.join(", ")));
        }
    }
    Ok(())
}

/// O que ficou sem valor no carimbo. Campo ligado sem valor sai em branco: nem a marca `{x}` nem o
/// texto velho do arquivo vão para o desenho.
fn pendencias_do_carimbo(d: &mut Drawing, m: &mut Models) -> Vec<String> {
    let Some(sh) = d.sheets.first().cloned() else { return vec![] };
    let Some(uid) = sh.modelo.clone() else { return vec![] };
    let valores = layout::sheet_fields(d, &sh, m);
    let Some(modelo) = d.modelo_mut(&uid) else { return vec![] };
    let mut out = vec![];
    let Some(arte) = modelo.arte.as_mut() else {
        for k in modelo.bloco.campos() {
            if valores.get(&k).is_none_or(|v| v.trim().is_empty()) {
                out.push(format!("campo '{k}' do carimbo sem valor"));
            }
        }
        return out;
    };
    for c in &mut arte.campos {
        let nome = c.nome();
        if !c.ligado || c.propriedade.is_empty() {
            // rótulo sem nada ao lado não é pendência de um valor velho
            if let Some(t) = &c.amostra {
                out.push(format!("campo '{nome}' do carimbo sem ligação: ficou o texto do arquivo, '{}'", t.texto));
            }
            continue;
        }
        let texto = crate::resolve(&c.propriedade, &valores);
        if texto.trim().is_empty() || texto.contains('{') {
            out.push(format!("campo '{nome}' do carimbo sem valor"));
            c.ligado = false;
            c.amostra = None;
        }
    }
    out
}

/// Onde vão as vistas em projeção; as tabelas e as vistas soltas (isométrica, planificada) ocupam o
/// que sobra.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Alinha {
    Centro,
    CimaEsquerda,
    BaixoEsquerda,
}

/// Como ocupar o que sobra das vistas em projeção.
#[derive(Clone, Copy)]
struct Variante {
    /// escala da isométrica (pode ser a normalizada abaixo da das outras vistas)
    isometrica: f64,
    /// a vista solta escolhe lugar antes das tabelas, que se dividem em volta dela
    soltas_antes: bool,
}

/// A escala normalizada logo abaixo.
fn escala_abaixo(s: f64) -> Option<f64> {
    ESCALAS_AUTO.iter().copied().find(|e| *e < s - 1e-9)
}

/// Vista que não se alinha com as outras: vai para qualquer lugar livre.
fn solta(v: Vista) -> bool {
    matches!(v, Vista::Isometrica | Vista::Planificada)
}

struct Trabalho<'a> {
    base: &'a Drawing,
    fonte: &'a Source,
    medidas: &'a [Medida],
    tabelas: &'a [TableKind],
    entre: &'a [(Vista, DimKind, crate::pontos::RefPonto, crate::pontos::RefPonto)],
    anotada: Option<Vista>,
    pedido: &'a Pedido,
    modelo: Option<&'a ModeloFolha>,
}

struct Folha {
    desenho: Drawing,
    avisos: Vec<String>,
    coube: bool,
}

impl Trabalho<'_> {
    /// A isométrica pode sair uma escala abaixo só quando há projeções para ganhar com isso e a
    /// escala não foi pedida.
    fn pode_reduzir_isometrica(&self) -> bool {
        self.pedido.escala.is_none() && self.medidas.iter().any(|x| x.vista == Vista::Isometrica) && self.medidas.iter().any(|x| !solta(x.vista))
    }

    /// Da preferida (tudo na mesma escala, tabelas primeiro) para as que apertam mais.
    fn variantes(&self, escala: f64) -> Vec<Variante> {
        let mut isometricas = vec![escala];
        if self.pode_reduzir_isometrica() {
            isometricas.extend(escala_abaixo(escala));
        }
        let trocar_ordem = !self.tabelas.is_empty() && self.medidas.iter().any(|x| solta(x.vista));
        isometricas
            .into_iter()
            .flat_map(|isometrica| [false, true].into_iter().filter(move |antes| !antes || trocar_ordem).map(move |soltas_antes| Variante { isometrica, soltas_antes }))
            .collect()
    }

    /// Escalas a tentar, da maior para a menor; a pedida é a única.
    fn escalas(&self, formato: Format) -> Vec<f64> {
        let p = self.pedido;
        if let Some(s) = p.escala {
            return vec![s];
        }
        let modelo = self.modelo.map(|x| no_formato(x, formato));
        let (a, b) = area(formato, p.norma, modelo.as_ref());
        let comprida = p.interromper && self.medidas.iter().any(|m| m.vao.is_some());
        let alinhadas: Vec<Medida> = self.medidas.iter().filter(|x| !solta(x.vista)).copied().collect();
        let soltas: Vec<Medida> = self.medidas.iter().filter(|x| solta(x.vista)).copied().collect();
        ESCALAS_AUTO
            .iter()
            .copied()
            .filter(|s| !(comprida && *s > 1.))
            .filter(|s| {
                std::iter::once(&alinhadas[..]).chain(soltas.chunks(1)).all(|x| {
                    let so_isometrica = x.iter().all(|m| m.vista == Vista::Isometrica);
                    let s = if so_isometrica && self.pode_reduzir_isometrica() { escala_abaixo(*s).unwrap_or(*s) } else { *s };
                    let g = Grade::nova(x, s, self.anotada, p.interromper);
                    g.largura() <= b[0] - a[0] && g.altura() <= b[1] - a[1]
                })
            })
            .collect()
    }

    /// Folha completa num formato e numa escala. As vistas entram numa grade folgada, ganham cotas e
    /// anotações e só então são arrumadas pelo tamanho que de fato ocupam.
    fn montar(&self, m: &mut Models, formato: Format, escala: f64, alinha: Alinha, variante: Variante, continuar: bool) -> Folha {
        let (p, fonte) = (self.pedido, self.fonte);
        let mut avisos = vec![];
        let mut d = self.base.clone();
        d.sheets[0].format = formato;
        let folha = d.sheets[0].id;
        let modelo = self.modelo.map(|x| no_formato(x, formato));
        let (a, b) = area(formato, p.norma, modelo.as_ref());
        if let Some(x) = modelo {
            d.aplicar_modelo(folha, x);
        }
        let livre = (a, b);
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
                d.add_view(folha, fonte.clone(), tipo, pos, if med.vista == Vista::Isometrica { variante.isometrica } else { escala })
            };
            if let Some(q) = med.vao.filter(|_| p.interromper).and_then(|v| crate::vistas::quebra_no_vao(v, escala)) {
                if let Some(v) = d.views.iter_mut().find(|v| v.id == id) {
                    v.quebras = vec![q];
                }
            }
            ids.push((med.vista, id));
        }

        // as tabelas entram já, para a automática não criar outra; o lugar delas vem no fim
        for kind in self.tabelas {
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
        let mut trilhas = vec![];
        for (vista, tipo, a, b) in self.entre {
            let Some((_, id)) = ids.iter().find(|x| x.0 == *vista) else { continue };
            if let Err(e) = crate::pontos::cotar(&mut d, m, *id, *tipo, *a, *b, &mut trilhas) {
                avisos.push(format!("cota não feita: {e}"));
            }
        }
        soltar_textos(&mut d, m);
        let anotada = self.anotada.and_then(|v| ids.iter().find(|x| x.0 == v));
        // se já não cabe só com as cotas, nem procura lugar para balões e soldas
        if !continuar && !compor(&mut d.clone(), m, &ids, self.anotada, alinha, livre, true, variante.soltas_antes) {
            return Folha { desenho: d, avisos, coube: false };
        }
        compor(&mut d, m, &ids, self.anotada, alinha, livre, false, false);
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
        let coube = compor(&mut d, m, &ids, None, alinha, livre, true, variante.soltas_antes);
        Folha { desenho: d, avisos, coube }
    }
}

/// Arruma a folha principal: vistas alinhadas, tabelas (com `tabelas`) e vistas soltas no que sobra.
/// Devolve se tudo coube sem se cruzar.
#[allow(clippy::too_many_arguments)]
fn compor(d: &mut Drawing, m: &mut Models, ids: &[(Vista, Id)], reservar: Option<Vista>, alinha: Alinha, area: (V2, V2), tabelas: bool, soltas_antes: bool) -> bool {
    let folha = d.sheets[0].id;
    let (soltas, mut alinhadas): (Vec<(Vista, Id)>, Vec<(Vista, Id)>) = ids.iter().copied().partition(|x| solta(x.0));
    let mut soltas = soltas;
    if alinhadas.is_empty() {
        std::mem::swap(&mut alinhadas, &mut soltas);
    }
    // as soltas saem do caminho enquanto o resto se arruma
    for (i, (_, id)) in soltas.iter().enumerate() {
        mover(d, *id, [-1e5, -1e4 * (i + 1) as f64]);
    }
    let fixos = arranjo::fixos(d, &d.sheets[0]);
    let mut coube = arrumar(d, m, &alinhadas, reservar, alinha, area);
    if coube && sobre_fixos(d, m, &alinhadas, &fixos) {
        // as vistas não passam por cima da legenda nem do símbolo de projeção
        let topo = fixos.iter().map(|x| x.hi[1] + arranjo::VAO).fold(area.0[1], f64::max);
        coube = arrumar(d, m, &alinhadas, reservar, alinha, ([area.0[0], topo], area.1)) && !sobre_fixos(d, m, &alinhadas, &fixos);
    }
    if tabelas && !soltas_antes {
        coube &= arranjo::colocar_tabelas(m, d, folha).is_empty();
    }
    let area_solta = arranjo::area_das_tabelas(d, &d.sheets[0]);
    for (k, (_, id)) in soltas.iter().enumerate() {
        let itens = geometria::itens_sem_tabelas(d, folha, m);
        let Some((lo, hi)) = arranjo::caixa_da_vista(d, m, *id, &itens) else { continue };
        let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
        let postas: Vec<Id> = alinhadas.iter().chain(&soltas[..k]).map(|x| x.1).collect();
        let mut ocupado = fixos.clone();
        ocupado.extend(arranjo::das_vistas(d, m, folha).into_iter().filter(|b| b.dono.is_some_and(|x| postas.contains(&x))));
        // o meio do grupo já posto: a solta fica o mais junto dele
        let grupo: Vec<&arranjo::Bloco> = ocupado.iter().filter(|b| b.tipo == arranjo::Tipo::Vista).collect();
        let n = grupo.len().max(1) as f64;
        let meio = grupo.iter().fold([0., 0.], |a, b| [a[0] + (b.lo[0] + b.hi[0]) / 2. / n, a[1] + (b.lo[1] + b.hi[1]) / 2. / n]);
        if tabelas && !soltas_antes {
            ocupado.extend(arranjo::das_tabelas(d, m, folha, &[]));
        }
        // antes das tabelas: embaixo e à direita, deixando o alto para elas; senão junto do grupo
        let nota = |p: V2| if soltas_antes { (-p[1], p[0]) } else { (-(p[0] + w / 2. - meio[0]).hypot(p[1] - h / 2. - meio[1]), 0.) };
        match arranjo::lugar(area_solta, &ocupado, w, h, nota) {
            Some(p) => mover(d, *id, [p[0] - lo[0], p[1] - h - lo[1]]),
            None => coube = false,
        }
    }
    if tabelas && soltas_antes {
        coube &= arranjo::colocar_tabelas(m, d, folha).is_empty();
    }
    coube
}

/// Desloca a vista com as notas dela.
fn mover(d: &mut Drawing, id: Id, delta: V2) {
    let somar = |q: &mut V2| {
        q[0] += delta[0];
        q[1] += delta[1];
    };
    if let Some(v) = d.views.iter_mut().find(|v| v.id == id) {
        somar(&mut v.pos);
    }
    for n in d.notes.iter_mut().filter(|n| n.view == Some(id)) {
        somar(&mut n.pos);
        if let Some(q) = n.leader.as_mut() {
            somar(q);
        }
    }
}

/// Alguma vista cruza a legenda ou o símbolo de projeção?
fn sobre_fixos(d: &Drawing, m: &mut Models, ids: &[(Vista, Id)], fixos: &[arranjo::Bloco]) -> bool {
    let folha = d.sheets[0].id;
    let itens = geometria::itens_sem_tabelas(d, folha, m);
    d.views.iter().filter(|v| v.sheet == folha && ids.iter().any(|x| x.1 == v.id)).any(|v| {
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
        if junto.len() == 1 || compor(&mut d.clone(), m, &junto, None, Alinha::Centro, area, false, false) {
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
        coube &= if i == 0 { compor(d, m, g, None, Alinha::Centro, area, false, false) } else { arrumar(d, m, g, None, Alinha::Centro, area) };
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
fn arrumar(d: &mut Drawing, m: &mut Models, ids: &[(Vista, Id)], reservar: Option<Vista>, alinha: Alinha, area: (V2, V2)) -> bool {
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
    let (sobra_x, sobra_y) = ((b[0] - a[0] - g.largura()).max(0.), (b[1] - a[1] - g.altura()).max(0.));
    let x0 = a[0] + if alinha == Alinha::Centro { sobra_x / 2. } else { 0. };
    let y0 = b[1] - match alinha {
        Alinha::Centro => sobra_y / 2.,
        Alinha::CimaEsquerda => 0.,
        Alinha::BaixoEsquerda => sobra_y,
    };
    for (id, c, l, meio) in vistas {
        let x = x0 + g.col[..c].iter().map(|k| k.iter().sum::<f64>()).sum::<f64>() + g.col[c][0] + g.col[c][1] / 2.;
        let y = y0 - g.lin[..l].iter().map(|k| k.iter().sum::<f64>()).sum::<f64>() - g.lin[l][0] - g.lin[l][1] / 2.;
        mover(d, id, [x - meio[0], y - meio[1]]);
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
    /// cotas por objeto cujo ponto sumiu do modelo, com o motivo
    pub cotas_perdidas: Vec<String>,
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
        for dm in &d.dims {
            let Some(v) = d.view(dm.view).filter(|v| v.sheet == sh.id) else { continue };
            c.cotas_perdidas.extend(crate::pontos::viva(dm, &v.source, m).1);
        }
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
