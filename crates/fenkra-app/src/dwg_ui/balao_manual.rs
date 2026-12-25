// SPDX-License-Identifier: LGPL-2.1-or-later
//! B619: o balão colocado à mão sobre uma peça mostra o número do item dela na lista de materiais e
//! fica ligado à peça, para o Atualizar renumerar. Fora de peça, o número é pedido.
//!
//! Em montagem, a peça sob o ponto é a de menor caixa projetada que o contém; em peça com lista de
//! corte, o item de centro mais perto.

use super::*;

/// Número de quem ainda não tem item.
pub const SEM_ITEM: &str = "?";

/// (item, chave na lista) da peça sob `p` (mm na folha), na vista dada.
pub fn peca_em(st: &mut DwgState, vista: Id, p: V2) -> Option<(String, String)> {
    if let Some(c) = &st.baloes.manual {
        if c.0 == vista && c.1 == p {
            return c.2.clone();
        }
    }
    let achado = procurar(st, vista, p);
    st.baloes.manual = Some((vista, p, achado.clone()));
    achado
}

fn procurar(st: &mut DwgState, vista: Id, p: V2) -> Option<(String, String)> {
    let v = st.d.view(vista)?.clone();
    let proj = st.models.proj(&st.d, v.id);
    let ax = proj.axes?;
    // caixa na folha de uma caixa do modelo
    let na_folha = |lo: V3, hi: V3| {
        let mut r: Option<(V2, V2)> = None;
        for k in 0..8 {
            let q = [0, 1, 2].map(|i| if k >> i & 1 == 0 { lo[i] } else { hi[i] });
            let s = layout::to_sheet(&v, &proj, ax.project(q));
            let (a, b) = r.unwrap_or((s, s));
            r = Some(([a[0].min(s[0]), a[1].min(s[1])], [b[0].max(s[0]), b[1].max(s[1])]));
        }
        r
    };
    let area = |lo: V3, hi: V3| na_folha(lo, hi).filter(|(a, b)| p[0] >= a[0] - 0.5 && p[0] <= b[0] + 0.5 && p[1] >= a[1] - 0.5 && p[1] <= b[1] + 0.5).map(|(a, b)| (b[0] - a[0]) * (b[1] - a[1]));
    let full = st.models.full(&v.source.path);
    if !v.source.path.to_lowercase().ends_with(".fka") {
        // peça estrutural: o item cujo centro está mais perto, até 15 mm no papel
        let fenkra_desenho::source::Model::Part(doc) = &st.models.load(&v.source).model else { return None };
        let dist = |c: V3| {
            let s = layout::to_sheet(&v, &proj, ax.project(c));
            (s[0] - p[0]).hypot(s[1] - p[1])
        };
        return fenkra_solidos::item_centers(doc)
            .into_iter()
            .map(|(item, c)| (dist(c), item))
            .filter(|x| x.0 <= 15.)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, item)| (item.to_string(), format!("item {item}")));
    }
    let a = std::fs::read_to_string(&full).ok().and_then(|t| fenkra_montagem::Assembly::from_json(&t).ok())?;
    let dir = full.parent().map(|d| d.to_path_buf());
    let itens = fenkra_montagem::bom::bom(&a, dir.as_deref(), fenkra_montagem::bom::BomLevel::Topo);
    let mut cache = fenkra_montagem::load::PartCache::default();
    let mut melhor: Option<(f64, String, String)> = None;
    for n in &a.nodes {
        let (fenkra_montagem::NodeKind::Part { path } | fenkra_montagem::NodeKind::SubAssembly { path }) = &n.kind else { continue };
        if !fenkra_montagem::view::shown(&a, n.id) || v.source.hidden.contains(&n.id.0) {
            continue;
        }
        let Some(sh) = fenkra_montagem::view::placed_shape(&a, n.id, dir.as_deref(), &mut cache) else { continue };
        let Some((lo, hi)) = sh.bbox() else { continue };
        let Some(tam) = area(lo, hi) else { continue };
        let cfg = a.config_de(n.id).to_string();
        let fp = fenkra_montagem::load::full_path(dir.as_deref(), path);
        let Some(r) = itens.iter().find(|r| r.path == fp && r.config == cfg) else { continue };
        if melhor.as_ref().is_none_or(|m| tam < m.0) {
            let chave = if cfg.is_empty() { path.clone() } else { format!("{path}#{cfg}") };
            melhor = Some((tam, r.item.clone(), chave));
        }
    }
    melhor.map(|m| (m.1, m.2))
}

#[cfg(test)]
mod testes {
    use super::*;
    use fenkra_montagem::{Assembly, NodeKind, Placement};

    #[test]
    fn balao_na_terceira_peca_mostra_o_item_dela() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let dir = std::env::temp_dir().join(format!("fenkra_balao_manual_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut a = Assembly::new("conjunto");
        for k in 0..3 {
            // três peças diferentes (PN próprio): três itens na lista
            let mut peca = fenkra_solidos::example_document();
            peca.props.pn = format!("PN-{k}");
            std::fs::write(dir.join(format!("p{k}.fkp")), peca.to_json()).unwrap();
            let onde = Placement { origin: [200. * k as f64, 0., 0.], ..Default::default() };
            a.add_component(&format!("P{k}"), NodeKind::Part { path: format!("p{k}.fkp") }, onde, None);
        }
        std::fs::write(dir.join("c.fka"), a.to_json()).unwrap();
        let mut d = Drawing::new("t", Format::A1);
        let folha = d.sheets[0].id;
        let fonte = Source { path: "c.fka".into(), display_state: String::new(), hidden: vec![] };
        let v = d.add_view(folha, fonte, ViewKind::Standard(Dir::Topo), [400., 300.], 0.5);
        let mut st = DwgState::new(d, None);
        st.models = Models::new(Some(dir.clone()));
        // vista de topo de -60 a 460 mm, centro em 200: a terceira peça (400) fica em 400 + 200 * 0,5
        let terceira = peca_em(&mut st, v, [500., 300.]).expect("sobre a terceira peça");
        let primeira = peca_em(&mut st, v, [300., 300.]).expect("sobre a primeira peça");
        assert_eq!((terceira.1.as_str(), primeira.1.as_str()), ("p2.fkp", "p0.fkp"));
        assert_ne!(terceira.0, primeira.0);
        assert_eq!(peca_em(&mut st, v, [100., 100.]), None, "fora de peça pede o número");
        let _ = std::fs::remove_dir_all(dir);
    }
}
