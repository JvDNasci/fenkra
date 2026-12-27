// SPDX-License-Identifier: LGPL-2.1-or-later
//! B488: as dobras formam uma árvore (aba sobre aba, aba na lateral de aba). Para planificar um ponto da
//! aba filha não basta a dobra dela: ele ainda precisa das dobras de baixo, mesmo estando além da ponta
//! delas. Antes cada dobra só movia o que estava na própria perna, e o terceiro nível em diante (a aba
//! sobre a aba sobre a aba, um furo na segunda aba, as linhas de dobra) ficava no lugar errado.
//!
//! As coordenadas de cada mapa (`c0`, `u`, `n`, `o`) são as da peça com as dobras de baixo feitas.
//! Planificar aplica a filha e depois os pais; dobrar aplica os pais e depois a filha.

use super::{geo3d, Ctx, KernelError, Shape, SheetMap, Xform, V3};
use fenkra_kernel::Bool;

/// Folga para dizer que um ponto está sobre a perna de uma dobra (mm).
const SOBRE: f64 = 1e-3;

/// O ponto (dobrado) está no material da perna reta da dobra `m`.
fn na_perna(m: &SheetMap, p: V3) -> bool {
    let (su, se, sn) = m.local(m.rot(p, -m.a));
    su >= -SOBRE && su <= m.length + SOBRE && se >= -SOBRE && se <= m.l + SOBRE && sn >= -m.t - SOBRE && sn <= SOBRE
}

/// Dobra em cuja perna a dobra `i` nasceu (a mais recente, se houver mais de uma).
pub(super) fn pai(maps: &[SheetMap], i: usize) -> Option<usize> {
    let m = &maps[i];
    let meio = geo3d::add(m.c0, geo3d::mul(m.ev, m.l / 2.));
    (0..i).rev().find(|j| na_perna(&maps[*j], meio))
}

/// A dobra e as de baixo dela, da filha para a raiz.
pub(super) fn cadeia(maps: &[SheetMap], i: usize) -> Vec<usize> {
    let mut c = vec![i];
    while let Some(p) = pai(maps, c[c.len() - 1]) {
        c.push(p);
    }
    c
}

fn planifica(maps: &[SheetMap], c: &[usize], p: V3) -> V3 {
    c.iter().fold(p, |q, i| maps[*i].to_flat(q))
}

fn dobra(maps: &[SheetMap], c: &[usize], p: V3) -> V3 {
    c.iter().rev().fold(p, |q, i| maps[*i].to_folded(q))
}

/// Aba filha cuja faixa (zona dobrada e perna) contém o ponto da chapa toda planificada, a mais alta da
/// árvore primeiro.
fn filha_no_plano(maps: &[SheetMap], p: V3) -> Option<usize> {
    (0..maps.len()).rev().find(|i| {
        let Some(j) = pai(maps, *i) else { return false };
        let c = cadeia(maps, j);
        let no_pai = dobra(maps, &c[1..], p);
        maps[j].local(no_pai).0 >= maps[j].ba - 1e-6 && maps[*i].holds(dobra(maps, &c, p), true)
    })
}

/// Leva um ponto do dobrado (`to_flat`) ou do planificado ao outro estado. Com `zona`, o que cai no
/// arco de uma dobra segue o arco.
pub(super) fn leva_ponto(maps: &[SheetMap], p: V3, to_flat: bool, zona: bool) -> V3 {
    let mut q = p;
    if to_flat {
        let mut pendente: Option<usize> = None;
        for i in (0..maps.len()).rev() {
            let m = &maps[i];
            let movido = match pendente {
                Some(j) if j != i => continue,
                Some(_) => Some(m.to_flat(q)),
                None => match zona.then(|| m.zone_unfold(q)).flatten() {
                    Some(z) => Some(z),
                    None => m.holds(q, false).then(|| m.to_flat(q)),
                },
            };
            if let Some(n) = movido {
                q = n;
                pendente = pai(maps, i);
            }
        }
        return q;
    }
    let mut depois = 0;
    if let Some(i) = filha_no_plano(maps, q) {
        let c = cadeia(maps, i);
        let base = dobra(maps, &c[1..], q);
        q = zona.then(|| maps[i].zone_fold(base)).flatten().unwrap_or_else(|| maps[i].to_folded(base));
        depois = i + 1;
    }
    for m in maps.iter().skip(depois) {
        match zona.then(|| m.zone_fold(q)).flatten() {
            Some(z) => q = z,
            None if m.holds(q, true) => q = m.to_folded(q),
            None => {}
        }
    }
    q
}

/// Movimento rígido que leva o que está junto de `meio` (ponto do planificado) de volta ao dobrado:
/// serve às pontas e direções de uma dobra nova feita na planificada, que passam um pouco da aba onde
/// ela nasce.
pub(super) fn volta_de(maps: &[SheetMap], meio: V3) -> impl Fn(V3) -> V3 + '_ {
    let c = filha_no_plano(maps, meio).or_else(|| (0..maps.len()).rev().find(|i| maps[*i].holds(meio, true))).map(|i| cadeia(maps, i)).unwrap_or_default();
    move |p| dobra(maps, &c, p)
}

/// Quanto cada ponta de uma aresta da planificada passa do trecho reto da aba em que `ponto` está,
/// quando a aresta corre ao longo dela (a lateral da aba). `(0, 0)` nas demais arestas.
pub(super) fn alem_da_perna(maps: &[SheetMap], ponto: V3, pontas: [V3; 2]) -> (f64, f64) {
    let Some(e) = geo3d::unit(geo3d::sub(pontas[1], pontas[0])) else { return (0., 0.) };
    for i in (0..maps.len()).rev() {
        let m = &maps[i];
        let c = cadeia(maps, i);
        let local = |p: V3| m.local(dobra(maps, &c[1..], p));
        let su = local(ponto).0;
        let dir = geo3d::sub(dobra(maps, &c[1..], geo3d::add(ponto, e)), dobra(maps, &c[1..], ponto));
        if geo3d::dot(dir, m.u).abs() < 0.999 || su < m.ba || su > m.ba + m.length || !m.holds(dobra(maps, &c[1..], ponto), true) {
            continue;
        }
        let alem = |p: V3| {
            let s = local(p).0;
            (m.ba - s).max(s - m.ba - m.length).max(0.)
        };
        return (alem(pontas[0]), alem(pontas[1]));
    }
    (0., 0.)
}

/// Linhas de dobra da dobra `i` no planificado.
pub(super) fn linha_no_plano(maps: &[SheetMap], i: usize, p: V3) -> V3 {
    match pai(maps, i) {
        Some(j) => planifica(maps, &cadeia(maps, j), p),
        None => {
            let mut q = p;
            for m in maps[..i].iter().rev() {
                if m.holds(q, false) {
                    q = m.to_flat(q);
                }
            }
            q
        }
    }
}

fn viva(s: &Shape) -> bool {
    !s.is_null() && s.face_count() > 0
}

fn forma_planifica(m: &SheetMap, s: &Shape) -> Result<Shape, String> {
    let k = |e: KernelError| e.0;
    s.transformed(Xform::Rotate(m.o, m.axis, -m.a.to_degrees())).map_err(k)?.transformed(Xform::Translate(geo3d::mul(m.u, m.ba))).map_err(k)
}

fn forma_dobra(m: &SheetMap, s: &Shape) -> Result<Shape, String> {
    let k = |e: KernelError| e.0;
    s.transformed(Xform::Translate(geo3d::mul(m.u, -m.ba))).map_err(k)?.transformed(Xform::Rotate(m.o, m.axis, m.a.to_degrees())).map_err(k)
}

impl Ctx<'_> {
    /// Leva a ferramenta de um comando para o estado atual da chapa: o pedaço que cai em cada aba
    /// gira junto com ela (dobrado ↔ planificado); o resto fica onde está.
    pub(super) fn map_tool(&self, tool: Shape, from_flat: bool, to_flat: bool) -> Result<Shape, String> {
        if from_flat == to_flat || self.sheet_maps.is_empty() || tool.is_null() {
            return Ok(tool);
        }
        let k = |e: KernelError| e.0;
        let maps = &self.sheet_maps;
        let mut rest = tool;
        // pedaços já movidos (no planificar, cada um espera a dobra de baixo)
        let mut movidos: Vec<(Shape, usize)> = vec![];
        if to_flat {
            for i in (0..maps.len()).rev() {
                let m = &maps[i];
                // os pedaços que esperavam esta dobra
                let (meus, outros): (Vec<_>, Vec<_>) = movidos.drain(..).partition(|p| p.1 == i);
                movidos = outros;
                let mut girados = vec![];
                for (s, _) in meus {
                    girados.push(forma_planifica(m, &s)?);
                }
                if viva(&rest) {
                    let reg = m.region(false)?;
                    let leg = rest.boolean(&reg, Bool::Common).map_err(k)?;
                    if viva(&leg) {
                        let sobra = rest.boolean(&reg, Bool::Cut).map_err(k)?;
                        // material no plano da aba que passa da ponta ou da lateral dela (orelha, prolongamento)
                        // é da aba inteiro: só a parte perto dela girava, e o resto sumia do plano
                        if viva(&sobra) && m.no_plano_da_perna(&rest)? {
                            girados.push(forma_planifica(m, &rest)?);
                            rest = Shape::empty();
                        } else {
                            rest = sobra;
                            girados.push(forma_planifica(m, &leg)?);
                        }
                    }
                }
                for s in girados {
                    match pai(maps, i) {
                        Some(j) => movidos.push((s, j)),
                        // chegou na base: volta ao bolo (uma dobra anterior por linha ainda pode movê-lo)
                        None => rest = if viva(&rest) { rest.compound(&s) } else { s },
                    }
                }
            }
        } else {
            return self.dobra_ferramenta(rest);
        }
        Ok(rest)
    }

    /// Planificado -> dobrado. Cada pedaço é tirado do planificado uma vez só, pela aba que o leva, e não
    /// volta a ser recortado pelas outras: a faixa de cada aba é mais larga que ela, e um pedaço já
    /// dobrado de uma aba caía na faixa da vizinha e era dobrado de novo. A exceção é a dobra por linha
    /// feita depois, que leva junto a aba inteira que estava sobre a perna dela.
    fn dobra_ferramenta(&self, tool: Shape) -> Result<Shape, String> {
        let k = |e: KernelError| e.0;
        let maps = &self.sheet_maps;
        let mut rest = tool;
        // (pedaço dobrado, dobra da raiz que o leva, dobra a partir da qual ainda pode ser levado)
        let mut prontos: Vec<(Shape, usize, usize)> = vec![];
        // primeiro as abas filhas, cuja faixa planificada passa da perna de baixo; depois as da base
        let filhas = (0..maps.len()).rev().filter(|i| pai(maps, *i).is_some());
        let da_base = (0..maps.len()).filter(|i| pai(maps, *i).is_none());
        for i in filhas.chain(da_base) {
            if !viva(&rest) {
                break;
            }
            let m = &maps[i];
            let c = cadeia(maps, i);
            let raiz = c[c.len() - 1];
            let no_plano = |mut s: Shape| -> Result<Shape, String> {
                for a in &c[1..] {
                    s = forma_planifica(&maps[*a], &s)?;
                }
                Ok(s)
            };
            // dobra os pais primeiro: a dobra `i` trabalha no referencial da perna onde ela nasceu
            let nos_pais = |mut s: Shape| -> Result<Shape, String> {
                for a in c[1..].iter().rev() {
                    s = forma_dobra(&maps[*a], &s)?;
                }
                Ok(s)
            };
            // perna reta da aba: gira junto com ela
            let (perna, fora) = rest.dividir(&no_plano(m.region(true)?)?).map_err(k)?;
            if viva(&perna) {
                rest = fora;
                prontos.push((forma_dobra(m, &nos_pais(perna)?)?, raiz, i + 1));
            }
            // zona da dobra: o contorno segue o arco. O que a ferramenta tem sobre a zona fora da faixa é
            // descartado: é ar dentro da dobra no planificado e cairia sobre a aba no dobrado
            if m.ba > 1e-9 && m.a > 1e-9 && viva(&rest) {
                let zona = rest.boolean(&no_plano(m.zona()?)?, Bool::Common).map_err(k)?;
                if viva(&zona) {
                    prontos.push((m.enrola(&nos_pais(zona)?)?, raiz, i + 1));
                }
                rest = rest.boolean(&no_plano(m.slab(0., m.ba, Some(1e4))?)?, Bool::Cut).map_err(k)?;
            }
        }
        // dobra por linha feita depois: leva a aba que nasceu do lado que gira
        for (s, raiz, desde) in prontos.iter_mut() {
            let d = &maps[*raiz];
            let meio = geo3d::add(d.c0, geo3d::mul(d.ev, d.l / 2.));
            for m in &maps[*desde..] {
                let (su, se, sn) = m.local(meio);
                if su >= m.ba - SOBRE && su <= m.ba + m.length + SOBRE && se >= -SOBRE && se <= m.l + SOBRE && sn >= -m.t - SOBRE && sn <= SOBRE {
                    *s = forma_dobra(m, s)?;
                }
            }
        }
        let mut partes: Vec<Shape> = prontos.into_iter().map(|p| p.0).collect();
        if viva(&rest) {
            partes.push(rest);
        }
        Shape::unir(&partes).map_err(k)
    }
}
