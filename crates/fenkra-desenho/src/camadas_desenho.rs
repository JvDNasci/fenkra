// SPDX-License-Identifier: LGPL-2.1-or-later
//! B607: camadas do desenho e aparência por peça em cada vista.
//!
//! **Camadas.** Cada item da folha cai numa camada pelo que ele é (aresta visível, oculta, cota,
//! anotação, moldura…), a não ser que a pessoa o mude de camada. A camada dá cor, espessura e tipo ao
//! que não tem aparência própria; desligada some, travada não se escolhe e a que não imprime fica fora
//! do PDF, do DXF e do DWG. Desenho sem camadas sai como sempre saiu.
//!
//! **Peças.** A vista guarda a aparência pela identidade do componente da montagem, nunca pelo número
//! da linha: a projeção se refaz quando a peça muda e as linhas são reconhecidas de novo, comparando
//! com a projeção da peça sozinha. A ordem de prioridade é linha, peça, vista, camada.

use crate::camadas::{Aparencia, Camada, TipoTraco};
use crate::layout::{Item, Prim, Style};
use crate::source::{Models, Proj};
use crate::{Drawing, Id, View, V2};
use serde::{Deserialize, Serialize};

/// Camadas de partida, na ordem da lista.
pub const PADRAO: [&str; 8] = ["Visíveis", "Ocultas", "Centro", "Finas", "Cotas", "Anotações", "Tabelas", "Moldura"];

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct AparenciaPeca {
    /// componente da montagem
    pub componente: u64,
    pub estilo: Aparencia,
}

/// Aparência guardada numa vista.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct AparenciaVista {
    /// da vista inteira
    #[serde(default)]
    pub vista: Aparencia,
    /// peças com aparência própria
    #[serde(default)]
    pub pecas: Vec<AparenciaPeca>,
    /// das peças sem aparência própria quando há alguma destacada (a referência em volta)
    #[serde(default)]
    pub resto: Aparencia,
}

impl AparenciaVista {
    pub fn vazia(&self) -> bool {
        *self == AparenciaVista::default()
    }
}

/// Traço do destaque: grosso e na cor do papel.
pub fn estilo_destaque() -> Aparencia {
    Aparencia { cor: Some([0, 0, 0]), espessura: Some(0.7), tipo: None }
}

/// Traço da referência em volta: fino e cinza.
pub fn estilo_referencia() -> Aparencia {
    Aparencia { cor: Some([150, 150, 150]), espessura: Some(0.18), tipo: None }
}

/// "Destacar peça nesta vista": a peça com linha grossa e o resto como referência. Chamar de novo com
/// outra peça acrescenta um destaque.
pub fn destacar_peca(v: &mut View, componente: u64) {
    let a = &mut v.aparencia;
    a.pecas.retain(|p| p.componente != componente);
    a.pecas.push(AparenciaPeca { componente, estilo: estilo_destaque() });
    if a.resto.vazia() {
        a.resto = estilo_referencia();
    }
}

/// Tira o destaque da vista.
pub fn tirar_destaque(v: &mut View) {
    v.aparencia.pecas.clear();
    v.aparencia.resto = Aparencia::default();
}

fn dist2_seg(p: V2, a: V2, b: V2) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0] * d[0] + d[1] * d[1];
    let t = if l > 0. { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l).clamp(0., 1.) } else { 0. };
    (p[0] - a[0] - t * d[0]).powi(2) + (p[1] - a[1] - t * d[1]).powi(2)
}

/// Fração da polilinha que corre sobre os segmentos (amostra vértices e meios).
fn sobre(pl: &[V2], segs: &[(V2, V2)], tol: f64) -> f64 {
    let mut amostras: Vec<V2> = vec![];
    for s in pl.windows(2) {
        for k in [0.25, 0.5, 0.75] {
            amostras.push([s[0][0] + (s[1][0] - s[0][0]) * k, s[0][1] + (s[1][1] - s[0][1]) * k]);
        }
    }
    if amostras.is_empty() {
        return 0.;
    }
    let n = amostras.iter().filter(|p| segs.iter().any(|(a, b)| dist2_seg(**p, *a, *b) <= tol * tol)).count();
    n as f64 / amostras.len() as f64
}

/// Segmentos da projeção do componente sozinho, nas coordenadas da vista.
fn segmentos_da_peca(d: &Drawing, v: &View, m: &mut Models, componente: u64) -> Vec<(V2, V2)> {
    let todos = m.componentes(&v.source);
    if !todos.iter().any(|c| c.0 == componente) {
        return vec![];
    }
    let mut so = v.clone();
    // identidade própria para o cache de projeções, fora da faixa dos ids do desenho
    so.id = Id(u64::MAX - v.id.0.wrapping_mul(1_000_003).wrapping_add(componente));
    so.source.hidden.extend(todos.iter().map(|c| c.0).filter(|c| *c != componente));
    so.hidden_lines = true;
    so.tangent_edges = true;
    let id = so.id;
    let mut rascunho = d.clone();
    rascunho.views.push(so);
    let p = m.proj(&rascunho, id);
    p.lines.iter().flat_map(|(pl, _)| pl.windows(2).map(|s| (s[0], s[1]))).collect()
}

/// Aparência de cada linha da projeção (peça por cima da vista). `None` quando a vista não muda nada.
pub fn aparencia_das_linhas(d: &Drawing, v: &View, p: &Proj, m: &mut Models) -> Option<Vec<Aparencia>> {
    let a = &v.aparencia;
    if a.vazia() {
        return None;
    }
    let pecas: Vec<(Aparencia, Vec<(V2, V2)>)> = a.pecas.iter().map(|x| (x.estilo, segmentos_da_peca(d, v, m, x.componente))).collect();
    // enquanto a projeção de uma peça destacada não chega, o resto não vira referência
    let pronto = pecas.iter().any(|x| !x.1.is_empty());
    Some(
        p.lines
            .iter()
            .map(|(pl, _)| {
                let da_peca = pecas.iter().find(|x| sobre(pl, &x.1, 0.05) > 0.95).map(|x| x.0);
                let nivel = da_peca.unwrap_or(if pronto { a.resto } else { Aparencia::default() });
                nivel.sobre(&a.vista)
            })
            .collect(),
    )
}

// ---------- camadas ----------

/// Cria as camadas de partida que faltarem.
pub fn garantir_padrao(d: &mut Drawing) {
    for n in PADRAO {
        if !d.camadas.iter().any(|c| c.nome == n) {
            d.camadas.push(Camada::nova(n));
        }
    }
}

/// Mudança pedida a várias camadas de uma vez; o que é `None` fica como está.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Mudanca {
    pub cor: Option<Option<[u8; 3]>>,
    pub espessura: Option<Option<f64>>,
    pub tipo: Option<Option<TipoTraco>>,
    pub ligada: Option<bool>,
    pub travada: Option<bool>,
    pub imprime: Option<bool>,
}

/// Aplica a mudança às camadas escolhidas. Devolve quantas mudaram.
pub fn editar(d: &mut Drawing, nomes: &[String], m: &Mudanca) -> usize {
    let mut n = 0;
    for c in d.camadas.iter_mut().filter(|c| nomes.contains(&c.nome)) {
        let antes = c.clone();
        if let Some(v) = m.cor {
            c.estilo.cor = v;
        }
        if let Some(v) = m.espessura {
            c.estilo.espessura = v;
        }
        if let Some(v) = m.tipo {
            c.estilo.tipo = v;
        }
        c.ligada = m.ligada.unwrap_or(c.ligada);
        c.travada = m.travada.unwrap_or(c.travada);
        c.imprime = m.imprime.unwrap_or(c.imprime);
        n += (*c != antes) as usize;
    }
    n
}

/// Leva os itens para a camada (vazia = volta à camada natural).
pub fn mover_para(d: &mut Drawing, itens: &[Id], camada: &str) {
    d.camada_do_item.retain(|x| !itens.contains(&x.0));
    if !camada.is_empty() {
        d.camada_do_item.extend(itens.iter().map(|i| (*i, camada.to_string())));
    }
}

/// Camadas cujo nome contém o filtro, sem diferenciar maiúsculas.
pub fn filtrar(d: &Drawing, filtro: &str) -> Vec<String> {
    let f = filtro.to_lowercase();
    d.camadas.iter().filter(|c| c.nome.to_lowercase().contains(&f)).map(|c| c.nome.clone()).collect()
}

/// Estado salvo das camadas.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct EstadoCamadas {
    pub nome: String,
    pub camadas: Vec<Camada>,
}

pub fn guardar_estado(d: &mut Drawing, nome: &str) {
    let e = EstadoCamadas { nome: nome.into(), camadas: d.camadas.clone() };
    match d.estados_camadas.iter_mut().find(|x| x.nome == nome) {
        Some(x) => *x = e,
        None => d.estados_camadas.push(e),
    }
}

/// Devolve as camadas ao estado; a criada depois dele fica como está.
pub fn aplicar_estado(d: &mut Drawing, nome: &str) -> bool {
    let Some(e) = d.estados_camadas.iter().find(|x| x.nome == nome).cloned() else { return false };
    for c in &mut d.camadas {
        if let Some(g) = e.camadas.iter().find(|g| g.nome == c.nome) {
            *c = g.clone();
        }
    }
    true
}

/// Camada de um item da folha.
pub fn camada_de(d: &Drawing, it: &Item) -> String {
    if let Some(o) = it.owner {
        if let Some((_, c)) = d.camada_do_item.iter().find(|x| x.0 == o) {
            return c.clone();
        }
    }
    let n = match it.owner {
        None => "Moldura",
        Some(o) if d.dims.iter().any(|x| x.id == o) => "Cotas",
        Some(o) if d.tables.iter().any(|x| x.id == o) => "Tabelas",
        Some(o) if d.notes.iter().any(|x| x.id == o) => "Anotações",
        _ => match &it.prim {
            Prim::Line { style: Style::Hidden, .. } => "Ocultas",
            Prim::Line { style: Style::Center, .. } => "Centro",
            Prim::Line { style: Style::Thin, .. } => "Finas",
            Prim::Text { .. } => "Anotações",
            _ => "Visíveis",
        },
    };
    n.to_string()
}

/// O item não se escolhe: a camada dele está travada ou desligada.
pub fn item_travado(d: &Drawing, id: Id) -> bool {
    d.camada_do_item.iter().find(|x| x.0 == id).map(|x| x.1.as_str()).or_else(|| {
        if d.dims.iter().any(|x| x.id == id) {
            Some("Cotas")
        } else if d.tables.iter().any(|x| x.id == id) {
            Some("Tabelas")
        } else if d.notes.iter().any(|x| x.id == id) {
            Some("Anotações")
        } else if d.views.iter().any(|x| x.id == id) {
            Some("Visíveis")
        } else {
            None
        }
    })
    .and_then(|n| d.camadas.iter().find(|c| c.nome == n))
    .is_some_and(|c| c.travada || !c.ligada)
}

/// Passa as camadas sobre os itens da folha. O que o item já tem próprio (linha, peça ou vista) vale
/// mais que a camada. Desenho sem camadas não muda.
pub fn aplicar(d: &Drawing, itens: &mut Vec<Item>) {
    if d.camadas.is_empty() {
        return;
    }
    itens.retain_mut(|it| {
        let nome = camada_de(d, it);
        let Some(c) = d.camadas.iter().find(|c| c.nome == nome) else { return true };
        if !c.ligada {
            return false;
        }
        it.camada = Some(nome);
        it.color = it.color.or(c.estilo.cor);
        if let Prim::Line { style, .. } = &mut it.prim {
            it.width = it.width.or(c.estilo.espessura);
            if let Some(t) = c.estilo.tipo {
                // o tipo muda o tracejado sem mudar a espessura que a linha tinha
                it.width = it.width.or(Some(style.width()));
                *style = match t {
                    TipoTraco::Continua => Style::Visible,
                    TipoTraco::Tracejada => Style::Hidden,
                    TipoTraco::TracoPonto => Style::Center,
                };
            }
        }
        true
    });
}

/// Os itens que vão para o papel e para os arquivos: sem as camadas marcadas para não imprimir.
pub fn so_o_que_imprime(d: &Drawing, itens: &mut Vec<Item>) {
    itens.retain(|it| it.camada.as_ref().is_none_or(|n| d.camadas.iter().find(|c| &c.nome == n).is_none_or(|c| c.imprime)));
}

#[cfg(test)]
#[path = "camadas_testes.rs"]
mod testes;
