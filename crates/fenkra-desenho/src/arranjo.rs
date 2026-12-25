// SPDX-License-Identifier: LGPL-2.1-or-later
//! B614: cada bloco da folha (vista com as anotações dela, tabela, legenda e símbolo de projeção)
//! reserva a sua área. Aqui os blocos são medidos pelo que de fato se desenha, as tabelas ganham
//! lugar entre eles (inteiras ou em até quatro blocos lado a lado) e, sem lugar, vão para folhas de
//! continuação.

use crate::layout::{self, Item};
use crate::ocupacao;
use crate::source::Models;
use crate::{geometria, Drawing, Id, Sheet, V2};

/// Folga entre dois blocos (mm).
pub const VAO: f64 = 3.;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tipo {
    Vista,
    Tabela,
    Legenda,
    /// símbolo do método de projeção, fora da legenda
    Projecao,
    /// anotação solta na folha
    Nota,
}

#[derive(Clone, Copy, Debug)]
pub struct Bloco {
    pub folha: Id,
    pub tipo: Tipo,
    pub dono: Option<Id>,
    pub lo: V2,
    pub hi: V2,
}

impl Bloco {
    /// Os dois blocos se cruzam? Encostar não conta.
    pub fn cruza(&self, o: &Bloco) -> bool {
        self.folha == o.folha && cruzam((self.lo, self.hi), (o.lo, o.hi))
    }
}

fn cruzam(a: (V2, V2), b: (V2, V2)) -> bool {
    (0..2).all(|k| a.0[k] < b.1[k] - 1e-6 && b.0[k] < a.1[k] - 1e-6)
}

pub(crate) fn envolve<'a>(itens: impl Iterator<Item = &'a Item>, mut caixa: Option<(V2, V2)>) -> Option<(V2, V2)> {
    for q in itens.flat_map(geometria::pontos) {
        let (a, b) = caixa.get_or_insert((q, q));
        for k in 0..2 {
            a[k] = a[k].min(q[k]);
            b[k] = b[k].max(q[k]);
        }
    }
    caixa
}

/// O que é da vista: desenho, rótulo, cotas, notas, balões, marcas de centro e as marcas das vistas
/// filhas (linha de corte, seta da auxiliar). `folha` são os itens da folha sem as tabelas.
pub(crate) fn itens_da_vista(d: &Drawing, m: &mut Models, id: Id, folha: &[Item]) -> Vec<Item> {
    // as marcas que esta vista faz na mãe têm esta vista como dona: saem de `view_items`, que não as
    // tem, para a caixa da filha não ir até a mãe
    let mut proprios = layout::view_items(d, id, m);
    let donos: Vec<Id> = d
        .dims
        .iter()
        .filter(|x| x.view == id)
        .map(|x| x.id)
        .chain(d.notes.iter().filter(|x| x.view == Some(id)).map(|x| x.id))
        .chain(d.centers.iter().filter(|x| x.view == id).map(|x| x.id))
        .collect();
    proprios.extend(folha.iter().filter(|it| it.owner.is_some_and(|o| donos.contains(&o))).cloned());
    proprios
}

pub(crate) fn caixa_da_vista(d: &Drawing, m: &mut Models, id: Id, folha: &[Item]) -> Option<(V2, V2)> {
    envolve(itens_da_vista(d, m, id, folha).iter(), None)
}

/// Legenda e símbolo de projeção da folha.
pub fn fixos(d: &Drawing, sh: &Sheet) -> Vec<Bloco> {
    let bloco = |tipo, (lo, hi): (V2, V2)| Bloco { folha: sh.id, tipo, dono: None, lo, hi };
    let mut out = vec![bloco(Tipo::Legenda, ocupacao::legenda_da_folha(d, sh))];
    if d.modelo_da_folha(sh).is_none() {
        out.extend(ocupacao::simbolo_caixa(d.title.style, sh.size()).map(|c| bloco(Tipo::Projecao, c)));
    }
    out
}

pub(crate) fn das_vistas(d: &Drawing, m: &mut Models, folha: Id) -> Vec<Bloco> {
    let itens = geometria::itens_sem_tabelas(d, folha, m);
    let ids: Vec<Id> = d.views.iter().filter(|v| v.sheet == folha).map(|v| v.id).collect();
    let mut out: Vec<Bloco> = ids.iter().filter_map(|id| caixa_da_vista(d, m, *id, &itens).map(|(lo, hi)| Bloco { folha, tipo: Tipo::Vista, dono: Some(*id), lo, hi })).collect();
    for n in d.notes.iter().filter(|n| n.sheet == folha && n.view.is_none()) {
        if let Some((lo, hi)) = envolve(itens.iter().filter(|it| it.owner == Some(n.id)), None) {
            out.push(Bloco { folha, tipo: Tipo::Nota, dono: Some(n.id), lo, hi });
        }
    }
    out
}

pub(crate) fn das_tabelas(d: &Drawing, m: &mut Models, folha: Id, fora: &[Id]) -> Vec<Bloco> {
    d.tables
        .iter()
        .filter(|t| !fora.contains(&t.id))
        .filter_map(|t| layout::tabela_caixa_na(m, d, t, folha, t.pos).map(|(lo, hi)| Bloco { folha, tipo: Tipo::Tabela, dono: Some(t.id), lo, hi }))
        .collect()
}

/// Todos os blocos de todas as folhas.
pub fn blocos(d: &Drawing, m: &mut Models) -> Vec<Bloco> {
    let _memoria = fenkra_solidos::lembrar_estrutura();
    let mut out = vec![];
    for sh in &d.sheets {
        out.extend(fixos(d, sh));
        out.extend(das_vistas(d, m, sh.id));
        out.extend(das_tabelas(d, m, sh.id, &[]));
    }
    out
}

/// Fração da área dentro da moldura que os blocos da primeira folha ocupam (os blocos não se cruzam).
pub fn ocupacao_util(d: &Drawing, m: &mut Models) -> f64 {
    let Some(sh) = d.sheets.first() else { return 0. };
    let (a, b) = ocupacao::moldura_da_folha(d, sh);
    let usado: f64 = blocos(d, m).iter().filter(|x| x.folha == sh.id).map(|x| (x.hi[0] - x.lo[0]) * (x.hi[1] - x.lo[1])).sum();
    usado / ((b[0] - a[0]) * (b[1] - a[1]))
}

/// Canto superior esquerdo livre para um bloco de `w` x `h`: o de maior nota.
pub(crate) fn lugar(area: (V2, V2), ocupado: &[Bloco], w: f64, h: f64, nota: impl Fn(V2) -> (f64, f64)) -> Option<V2> {
    let mut xs = vec![area.1[0] - w, area.0[0]];
    let mut ys = vec![area.1[1], area.0[1] + h];
    for o in ocupado {
        xs.extend([o.lo[0] - VAO - w, o.hi[0] + VAO]);
        ys.extend([o.lo[1] - VAO, o.hi[1] + VAO + h]);
    }
    let livre = |x: f64, y: f64| {
        x >= area.0[0] - 1e-6
            && x + w <= area.1[0] + 1e-6
            && y <= area.1[1] + 1e-6
            && y - h >= area.0[1] - 1e-6
            && !ocupado.iter().any(|o| cruzam(([x - VAO, y - h - VAO], [x + w + VAO, y + VAO]), (o.lo, o.hi)))
    };
    let mut melhor: Option<((f64, f64), V2)> = None;
    for x in &xs {
        for y in &ys {
            let n = nota([*x, *y]);
            if melhor.is_none_or(|b| n > b.0) && livre(*x, *y) {
                melhor = Some((n, [*x, *y]));
            }
        }
    }
    melhor.map(|x| x.1)
}

/// Área das tabelas: 5 mm para dentro da moldura.
pub(crate) fn area_das_tabelas(d: &Drawing, sh: &Sheet) -> (V2, V2) {
    let (a, b) = ocupacao::moldura_da_folha(d, sh);
    ([a[0] + 5., a[1] + 5.], [b[0] - 5., b[1] - 5.])
}

fn ajustar(d: &mut Drawing, id: Id, f: impl FnOnce(&mut crate::Table)) {
    if let Some(t) = d.tables.iter_mut().find(|t| t.id == id) {
        f(t);
    }
}

fn medida(m: &mut Models, d: &Drawing, id: Id) -> Option<(f64, f64)> {
    let t = d.tables.iter().find(|t| t.id == id)?;
    layout::tabela_caixa_na(m, d, t, t.sheet, [0., 0.]).map(|(lo, hi)| (hi[0] - lo[0], hi[1] - lo[1]))
}

/// Põe a tabela na folha, inteira ou dividida em até quatro blocos lado a lado.
fn na_folha(m: &mut Models, d: &mut Drawing, id: Id, folha: Id, fora: &[Id]) -> bool {
    let Some(sh) = d.sheet(folha).cloned() else { return false };
    let mut ocupado = fixos(d, &sh);
    ocupado.extend(das_vistas(d, m, folha));
    ocupado.extend(das_tabelas(d, m, folha, fora));
    let area = area_das_tabelas(d, &sh);
    let Some(linhas) = d.tables.iter().find(|t| t.id == id).map(|t| crate::tabela::dados(m, t, d).data.rows.len()) else { return false };
    for k in 1..=4 {
        let n = if k == 1 { 0 } else { linhas.div_ceil(k) };
        if k > 1 && (n == 0 || n >= linhas) {
            continue;
        }
        ajustar(d, id, |t| {
            t.sheet = folha;
            t.cfg.dividir = n;
            t.cfg.em_folhas = false;
        });
        let Some((w, h)) = medida(m, d, id) else { return true };
        if let Some(p) = lugar(area, &ocupado, w, h, |p| (p[0], p[1])) {
            ajustar(d, id, |t| t.pos = p);
            return true;
        }
    }
    ajustar(d, id, |t| t.cfg.dividir = 0);
    false
}

/// Acha lugar para as tabelas na folha delas, sem cobrir vistas, legenda ou outra tabela. Devolve as
/// que não couberam.
pub fn colocar_tabelas(m: &mut Models, d: &mut Drawing, folha: Id) -> Vec<Id> {
    let mut falta: Vec<Id> = d.tables.iter().filter(|t| t.sheet == folha).map(|t| t.id).collect();
    let todas = falta.clone();
    for id in todas {
        let fora = falta.clone();
        if na_folha(m, d, id, folha, &fora) {
            falta.retain(|x| *x != id);
        }
    }
    falta
}

/// Leva as tabelas sem lugar para folhas de continuação; a comprida demais para uma folha segue pelas
/// folhas seguintes. Devolve as que nem assim cabem (mais largas que a folha).
pub fn continuar(m: &mut Models, d: &mut Drawing, mut falta: Vec<Id>) -> Vec<Id> {
    let Some(primeira) = d.sheets.first().map(|s| s.id) else { return falta };
    let mut sobra = vec![];
    while !falta.is_empty() {
        let id = falta.remove(0);
        let mut fora = falta.clone();
        fora.extend(&sobra);
        fora.push(id);
        let existentes: Vec<Id> = d.sheets.iter().skip(1).map(|s| s.id).collect();
        if existentes.into_iter().any(|f| na_folha(m, d, id, f, &fora)) {
            continue;
        }
        let nova = d.add_sheet_como(primeira);
        if na_folha(m, d, id, nova, &fora) {
            continue;
        }
        if !em_folhas(m, d, id, nova) {
            d.sheets.retain(|s| s.id != nova);
            sobra.push(id);
        }
    }
    sobra
}

/// Divide as linhas por folhas, a partir da folha vazia `nova`.
fn em_folhas(m: &mut Models, d: &mut Drawing, id: Id, nova: Id) -> bool {
    let Some(sh) = d.sheet(nova).cloned() else { return false };
    let Some(linhas) = d.tables.iter().find(|t| t.id == id).map(|t| crate::tabela::dados(m, t, d).data.rows.len()) else { return false };
    let (area, ocupado) = (area_das_tabelas(d, &sh), fixos(d, &sh));
    let mut n = linhas;
    while n > 1 {
        n -= (n / 10).max(1);
        ajustar(d, id, |t| {
            t.sheet = nova;
            t.cfg.dividir = n;
            t.cfg.em_folhas = true;
        });
        let Some((w, h)) = medida(m, d, id) else { return false };
        if let Some(p) = lugar(area, &ocupado, w, h, |p| (p[0], p[1])) {
            ajustar(d, id, |t| t.pos = p);
            for _ in 1..linhas.div_ceil(n) {
                d.add_sheet_como(nova);
            }
            return true;
        }
    }
    false
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{Format, Source, Table, TableKind};

    #[test]
    fn tabela_maior_que_a_folha_segue_em_folhas_sem_tocar_na_legenda() {
        let mut d = Drawing::new("D", Format::A4);
        let folha = d.sheets[0].id;
        for i in 0..300 {
            d.revisoes.push(crate::modelo_folha::Revisao { rev: i.to_string(), ..Default::default() });
        }
        let id = d.alloc();
        d.tables.push(Table { id, sheet: folha, kind: TableKind::Revisoes, source: Source { path: String::new(), display_state: String::new(), hidden: vec![] }, pos: [0., 0.], level: Default::default(), cfg: Default::default() });
        let mut m = Models::new(None);
        let falta = colocar_tabelas(&mut m, &mut d, folha);
        assert_eq!(falta, vec![id]);
        assert!(continuar(&mut m, &mut d, falta).is_empty());
        assert!(d.sheets.len() > 2 && d.tables[0].cfg.em_folhas);
        let blocos = blocos(&d, &mut m);
        let area = ocupacao::area_moldura(&d.sheets[1]);
        for (i, a) in blocos.iter().enumerate() {
            assert!(a.lo[0] >= area.0[0] - 1. && a.hi[0] <= area.1[0] + 1. && a.lo[1] >= area.0[1] - 1. && a.hi[1] <= area.1[1] + 1., "{a:?}");
            assert!(!blocos[i + 1..].iter().any(|b| a.cruza(b)), "{a:?}");
        }
        assert!(blocos.iter().filter(|b| b.tipo == Tipo::Tabela).count() > 1);
    }
}
