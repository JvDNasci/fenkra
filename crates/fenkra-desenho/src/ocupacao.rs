// SPDX-License-Identifier: LGPL-2.1-or-later
//! B415: o que cabe na folha. Tabelas não podem cair sobre a legenda nem sair da moldura (o `pos`
//! da tabela é o canto superior esquerdo, com y contado de baixo, então um y pequeno faz a tabela
//! descer para dentro da legenda ou para fora da folha). Aqui ficam a área livre, a conferência
//! com aviso, a realocação e a escolha da escala automática em lista padronizada.

use crate::layout;
use crate::novo::ESCALAS_AUTO;
use crate::source::Models;
use crate::{Drawing, Id, Sheet, TitleStyle, V2};

/// Folga entre a tabela e o que está em volta (mm).
const FOLGA: f64 = 5.;

/// Caixa da legenda (carimbo), do canto inferior esquerdo ao superior direito, na folha.
/// No estilo ANSI inclui o quadro de tolerâncias gerais à esquerda.
pub fn legenda_caixa(estilo: TitleStyle, folha: V2) -> (V2, V2) {
    let (largura, altura) = match estilo {
        TitleStyle::Iso7200 => (180., 36.),
        TitleStyle::Abnt => (175., 50.),
        TitleStyle::Ansi => (178. + 70., 40.),
        TitleStyle::Simples => (150., 18.),
    };
    let (x1, y0) = (folha[0] - 10., 10.);
    ([x1 - largura, y0], [x1, y0 + altura])
}

/// Caixa do símbolo do método de projeção quando ele fica fora da legenda (acima dela, à direita).
pub fn simbolo_caixa(estilo: TitleStyle, folha: V2) -> Option<(V2, V2)> {
    if estilo == TitleStyle::Abnt {
        return None;
    }
    let topo = legenda_caixa(estilo, folha).1[1];
    Some(([folha[0] - 40., topo + 2.], [folha[0] - 12., topo + 15.]))
}

/// Área dentro da moldura (margem de arquivamento de 20 mm à esquerda, 10 mm nos demais lados).
pub fn area_moldura(sh: &Sheet) -> (V2, V2) {
    let [w, h] = sh.size();
    ([20., 10.], [w - 10., h - 10.])
}

/// Caixa da legenda da folha: a do modelo de folha (B512) quando a folha usa um, senão a da
/// legenda pronta do desenho.
pub fn legenda_da_folha(d: &Drawing, sh: &Sheet) -> (V2, V2) {
    match d.modelo_da_folha(sh) {
        Some(m) => m.caixa_do_bloco(sh.size()),
        None => legenda_caixa(d.title.style, sh.size()),
    }
}

/// Área dentro da moldura da folha, com as margens do modelo de folha (B512) quando houver.
pub fn moldura_da_folha(d: &Drawing, sh: &Sheet) -> (V2, V2) {
    match d.modelo_da_folha(sh) {
        Some(m) => m.moldura(sh.size()),
        None => area_moldura(sh),
    }
}

fn cruza(a: (V2, V2), b: (V2, V2)) -> bool {
    a.0[0] < b.1[0] - 1e-9 && b.0[0] < a.1[0] - 1e-9 && a.0[1] < b.1[1] - 1e-9 && b.0[1] < a.1[1] - 1e-9
}

fn dentro(a: (V2, V2), area: (V2, V2)) -> bool {
    a.0[0] >= area.0[0] - 1e-9 && a.0[1] >= area.0[1] - 1e-9 && a.1[0] <= area.1[0] + 1e-9 && a.1[1] <= area.1[1] + 1e-9
}

/// O que há de errado com a posição da tabela.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Problema {
    /// invade a legenda
    SobreLegenda,
    /// passa da moldura da folha
    ForaDaFolha,
}

/// Aviso de uma tabela mal posicionada.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct AvisoTabela {
    pub tabela: Id,
    pub problema: Problema,
}

impl AvisoTabela {
    /// Texto para a pessoa (a interface traduz pela mesma frase).
    pub fn texto(&self) -> &'static str {
        match self.problema {
            Problema::SobreLegenda => "A tabela está sobre a legenda da folha.",
            Problema::ForaDaFolha => "A tabela sai da moldura da folha.",
        }
    }
}

/// Caixa que a tabela ocupa na folha onde ela mora (com todos os blocos lado a lado).
pub fn caixa_da_tabela(m: &mut Models, d: &Drawing, id: Id) -> Option<(V2, V2)> {
    let t = d.tables.iter().find(|t| t.id == id)?;
    layout::tabela_caixa(m, d, t, t.pos)
}

/// Confere todas as tabelas do desenho.
pub fn avisos_de_tabelas(m: &mut Models, d: &Drawing) -> Vec<AvisoTabela> {
    let mut out = vec![];
    for t in &d.tables {
        let Some(sh) = d.sheet(t.sheet) else { continue };
        let Some((lo, hi)) = layout::tabela_caixa(m, d, t, t.pos) else { continue };
        let area = moldura_da_folha(d, sh);
        if !dentro((lo, hi), area) {
            out.push(AvisoTabela { tabela: t.id, problema: Problema::ForaDaFolha });
        } else if cruza((lo, hi), legenda_da_folha(d, sh)) {
            out.push(AvisoTabela { tabela: t.id, problema: Problema::SobreLegenda });
        }
    }
    out
}

/// Caixa de cada vista na folha (para a tabela não cair sobre o desenho).
fn caixas_das_vistas(m: &mut Models, d: &Drawing, folha: Id) -> Vec<(V2, V2)> {
    let ids: Vec<Id> = d.views.iter().filter(|v| v.sheet == folha).map(|v| v.id).collect();
    ids.into_iter()
        .filter_map(|id| {
            let v = d.view(id)?;
            let p = m.proj(d, id);
            if p.lines.is_empty() {
                return None;
            }
            let (a, b) = (layout::to_sheet(v, &p, p.lo), layout::to_sheet(v, &p, p.hi));
            Some(([a[0].min(b[0]), a[1].min(b[1])], [a[0].max(b[0]), a[1].max(b[1])]))
        })
        .collect()
}

/// Leva a tabela para um canto livre da folha: fora da legenda, dentro da moldura e, se houver
/// lugar, sem cobrir vistas nem outras tabelas. Devolve a posição nova (canto superior esquerdo),
/// ou `None` quando nem a folha vazia comporta a tabela (aí só resta avisar).
pub fn posicao_livre(m: &mut Models, d: &Drawing, id: Id) -> Option<V2> {
    posicao(m, d, id, true).or_else(|| posicao(m, d, id, false))
}

/// Posição livre; `estrito` também foge das vistas e das outras tabelas.
fn posicao(m: &mut Models, d: &Drawing, id: Id, estrito: bool) -> Option<V2> {
    let t = d.tables.iter().find(|t| t.id == id)?;
    let sh = d.sheet(t.sheet)?;
    let (lo, hi) = layout::tabela_caixa(m, d, t, t.pos)?;
    let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
    let area = moldura_da_folha(d, sh);
    let legenda = legenda_da_folha(d, sh);
    let vistas = caixas_das_vistas(m, d, t.sheet);
    let outras: Vec<(V2, V2)> = d.tables.iter().filter(|o| o.id != id && o.sheet == t.sheet).filter_map(|o| layout::tabela_caixa(m, d, o, o.pos)).collect();
    // cantos candidatos (canto superior esquerdo da tabela): alto à direita, alto à esquerda,
    // acima da legenda à direita, acima da legenda à esquerda
    let (x_esq, x_dir) = (area.0[0] + FOLGA, area.1[0] - FOLGA - w);
    let (y_alto, y_baixo) = (area.1[1] - FOLGA, legenda.1[1] + FOLGA + h);
    // e, por último, do outro lado do carimbo, rente à moldura de baixo (B602)
    let candidatos = [[x_dir, y_alto], [x_esq, y_alto], [x_dir, y_baixo], [x_esq, y_baixo], [x_esq, area.0[1] + FOLGA + h]];
    let caixa = |p: V2| ([p[0], p[1] - h], [p[0] + w, p[1]]);
    let valido = |p: V2, estrito: bool| {
        let c = caixa(p);
        dentro(c, area) && !cruza(c, legenda) && (!estrito || (!vistas.iter().any(|v| cruza(c, *v)) && !outras.iter().any(|o| cruza(c, *o))))
    };
    candidatos.iter().copied().find(|p| valido(*p, estrito))
}

/// B602: acha lugar para a tabela sem mexer no carimbo: primeiro trocando de lado, depois dividindo
/// em 2 a 5 blocos. Devolve a posição e as linhas por bloco.
pub fn acomodar_tabela(m: &mut Models, d: &Drawing, id: Id) -> Option<(V2, usize)> {
    let t = d.tables.iter().find(|t| t.id == id)?.clone();
    let linhas = crate::tabela::dados(m, &t, d).data.rows.len();
    let mut divisoes = vec![t.cfg.dividir];
    divisoes.extend((2..=5).map(|k| linhas.div_ceil(k)).filter(|n| *n > 0 && *n < linhas));
    let mut c = d.clone();
    for estrito in [true, false] {
        for &n in &divisoes {
            if let Some(t) = c.tables.iter_mut().find(|t| t.id == id) {
                t.cfg.dividir = n;
                t.cfg.em_folhas = false;
            }
            if let Some(p) = posicao(m, &c, id, estrito) {
                return Some((p, n));
            }
        }
    }
    None
}

/// Realoca as tabelas que caem sobre a legenda ou fora da folha. Devolve as que mudaram de lugar.
/// As que não cabem em lugar nenhum ficam como estão (o aviso continua valendo).
pub fn realocar_tabelas(m: &mut Models, d: &mut Drawing) -> Vec<Id> {
    let mut mudou = vec![];
    for a in avisos_de_tabelas(m, d) {
        if let Some(p) = posicao_livre(m, d, a.tabela) {
            if let Some(t) = d.tables.iter_mut().find(|t| t.id == a.tabela) {
                t.pos = p;
                mudou.push(a.tabela);
            }
        }
    }
    mudou
}

/// B602: menor folha e escala padronizada para três vistas de uma peça de `dims` = [largura,
/// profundidade, altura] mm. Prefere 1:1 (ou ampliado); peça grande fica na menor folha, a partir do
/// A3, em que a redução não passa de 1:5.
pub fn formato_sugerido(dims: [f64; 3]) -> (crate::Format, f64) {
    use crate::Format::{A0, A1, A2, A3, A4};
    // frente + lateral lado a lado; frente + superior uma sobre a outra
    let (w, h) = (dims[0] + dims[1], dims[2] + dims[1]);
    let escala = |f: crate::Format| {
        let s = f.size();
        // moldura 20/10/10/10, 30 mm entre vistas e 40 mm do carimbo
        escala_que_cabe(w, h, s[0] - 30. - 30., s[1] - 20. - 30. - 40.).0
    };
    let todos = [A4, A3, A2, A1, A0];
    if let Some(f) = todos.into_iter().find(|f| escala(*f) >= 1.) {
        return (f, escala(f));
    }
    let f = todos[1..].iter().copied().find(|f| escala(*f) >= 0.2).unwrap_or(A0);
    (f, escala(f))
}

/// Maior escala da lista padronizada em que um conjunto de `largura` x `altura` (mm do modelo, em
/// escala 1) cabe na área `area_w` x `area_h` (mm da folha). Considera os dois lados; se nem a
/// menor da lista serve, devolve a menor e `false`.
pub fn escala_que_cabe(largura: f64, altura: f64, area_w: f64, area_h: f64) -> (f64, bool) {
    if largura <= 0. || altura <= 0. {
        return (1., true);
    }
    match ESCALAS_AUTO.iter().copied().find(|s| largura * s <= area_w && altura * s <= area_h) {
        Some(s) => (s, true),
        None => (ESCALAS_AUTO[ESCALAS_AUTO.len() - 1], false),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{Format, Source, Table, TableKind};

    #[test]
    fn formato_sugerido_pelo_tamanho_da_peca() {
        // A4 deitado: área útil 237 x 120; peça 60 x 40 x 30 pede 100 x 70: cabe em 1:1 ou mais
        let (f, e) = formato_sugerido([60., 40., 30.]);
        assert!(f == Format::A4 && e >= 1.);
        // 150 + 100 = 250 > 237 no A4; no A3 (360 x 207) cabe em 1:1
        assert_eq!(formato_sugerido([150., 100., 80.]), (Format::A3, 1.));
        // chassi de 3 m: redução
        let (f, e) = formato_sugerido([3000., 800., 900.]);
        assert!(e < 1. && f != Format::A4, "{f:?} {e}");
    }

    #[test]
    fn tabela_comprida_troca_de_lado_ou_divide_sem_tocar_no_carimbo() {
        let mut d = Drawing::new("D", Format::A4);
        let sheet = d.sheets[0].id;
        for i in 0..50 {
            d.revisoes.push(crate::modelo_folha::Revisao { rev: i.to_string(), ..Default::default() });
        }
        let id = d.alloc();
        // 50 linhas de 5,32 mm passam dos 190 mm de moldura do A4: tem de dividir
        d.tables.push(Table { id, sheet, kind: TableKind::Revisoes, source: Source { path: String::new(), display_state: String::new(), hidden: vec![] }, pos: [100., 100.], level: Default::default(), cfg: Default::default() });
        let mut m = Models::new(None);
        assert!(!avisos_de_tabelas(&mut m, &d).is_empty());
        let (pos, n) = acomodar_tabela(&mut m, &d, id).expect("cabe dividida");
        assert!(n > 0 && n < 50);
        let t = d.tables.last_mut().unwrap();
        t.pos = pos;
        t.cfg.dividir = n;
        assert!(avisos_de_tabelas(&mut m, &d).is_empty());
    }
}
