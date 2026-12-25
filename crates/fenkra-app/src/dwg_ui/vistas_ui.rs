// SPDX-License-Identifier: LGPL-2.1-or-later
//! B614: os comandos de vista interrompida, corte local, vista auxiliar e cotas em lote. A conta
//! mora em `fenkra_desenho::vistas` e `fenkra_desenho::lote`; aqui ficam os cliques, a dica, a
//! prévia e os campos da vista.

use super::*;
use fenkra_desenho::lote::{self, Modo};
use fenkra_desenho::source::Proj;
use fenkra_desenho::vistas::{self, Quebra};

/// Estes comandos (todos agem sobre a vista selecionada).
pub(super) fn e_daqui(tool: u8) -> bool {
    (c::QUEBRA..=c::ORDENADA).contains(&tool)
}

fn modo(tool: u8) -> Option<Modo> {
    match tool {
        c::CADEIA => Some(Modo::Cadeia),
        c::BASE => Some(Modo::Base),
        c::ORDENADA => Some(Modo::Ordenada),
        _ => None,
    }
}

/// O que fazer agora, no alto da folha.
pub(super) fn dica(st: &DwgState) -> Option<&'static str> {
    let tool = st.tool.filter(|t| e_daqui(*t))?;
    let n = st.clicks.len();
    Some(match tool {
        c::QUEBRA if n == 0 => "Clique o começo do trecho a tirar; Enter escolhe sozinho",
        c::QUEBRA => "Clique o fim do trecho a tirar",
        c::LOCAL if n < 3 => "Clique os pontos do contorno na vista",
        c::LOCAL => "Clique mais pontos; Enter ou duplo clique corta",
        c::AUX if n == 0 => "Clique a aresta inclinada da vista",
        c::AUX => "Clique onde a vista auxiliar vai ficar",
        _ if st.corte_pronto => "Clique o lado das cotas: acima, abaixo ou de um dos lados",
        _ => "Clique os pontos; Enter conclui (sem cliques: pontas e furos)",
    })
}

/// Vista selecionada e a projeção dela.
fn alvo(st: &mut DwgState) -> Option<(View, Proj)> {
    let v = parent_of(st).and_then(|id| st.d.view(id)).cloned()?;
    let p = st.models.proj(&st.d, v.id);
    Some((v, p))
}

fn fim(st: &mut DwgState, sel: Id) {
    st.tool = None;
    st.clicks.clear();
    st.corte_pronto = false;
    st.sel = Some(sel);
}

/// Enter: conclui o passo que dá para concluir. `true` se fez algo.
pub(super) fn terminar(st: &mut DwgState) -> bool {
    let Some(tool) = st.tool.filter(|t| e_daqui(*t)) else { return false };
    match tool {
        c::QUEBRA if st.clicks.is_empty() => {
            let Some((v, p)) = alvo(st) else { return false };
            match vistas::sugerir(&p, v.scale) {
                Some(q) => interromper(st, v.id, q),
                None => st.toast = Some((tr("Não há trecho sem detalhe que valha a pena tirar: clique o começo e o fim").to_string(), true)),
            }
            true
        }
        c::LOCAL if st.clicks.len() >= 3 => {
            rasgar(st);
            true
        }
        _ if modo(tool).is_some() && !st.corte_pronto && st.clicks.len() != 1 => {
            st.corte_pronto = true;
            true
        }
        _ => false,
    }
}

fn interromper(st: &mut DwgState, id: Id, q: Quebra) {
    if let Some(v) = st.d.views.iter_mut().find(|v| v.id == id) {
        // uma faixa nova no mesmo lado substitui a que se sobrepõe
        v.quebras.retain(|o| o.vertical != q.vertical || o.ate <= q.de || o.de >= q.ate);
        v.quebras.push(q);
    }
    fim(st, id);
}

fn rasgar(st: &mut DwgState) {
    let Some((v, p)) = alvo(st) else { return };
    let pts: Vec<V2> = st.clicks.iter().map(|m| layout::from_sheet(&v, &p, *m)).collect();
    if vistas::cortar_local(&mut st.d, v.id, pts, 0.) {
        fim(st, v.id);
    } else {
        st.toast = Some((tr("O corte local precisa de uma vista com sólido (não vale em corte, detalhe ou planificada)").to_string(), true));
        st.clicks.clear();
    }
}

/// Trecho reto da projeção mais perto do ponto `q` (plano da vista), a até `raio`.
fn aresta_perto(p: &Proj, q: V2, raio: f64) -> Option<(V2, V2)> {
    let dist = |a: V2, b: V2| {
        let (d, w) = ([b[0] - a[0], b[1] - a[1]], [q[0] - a[0], q[1] - a[1]]);
        let t = ((w[0] * d[0] + w[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-18)).clamp(0., 1.);
        (w[0] - d[0] * t).hypot(w[1] - d[1] * t)
    };
    p.lines.iter().filter(|(pl, _)| pl.len() == 2).map(|(pl, _)| (dist(pl[0], pl[1]), (pl[0], pl[1]))).filter(|(d, _)| *d <= raio).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
}

/// Um clique da ferramenta. `snap` prende o ponto no vértice da vista.
pub(super) fn clique(st: &mut DwgState, m: V2, snap: &SnapFn) {
    let Some(tool) = st.tool else { return };
    let Some((v, p)) = alvo(st) else { return };
    if p.calculando || p.axes.is_none() {
        return;
    }
    match tool {
        c::QUEBRA => {
            st.clicks.push(m);
            if st.clicks.len() < 2 {
                return;
            }
            let (a, b) = (layout::from_sheet(&v, &p, st.clicks[0]), layout::from_sheet(&v, &p, st.clicks[1]));
            let vertical = (b[1] - a[1]).abs() > (b[0] - a[0]).abs();
            let k = usize::from(vertical);
            let q = Quebra { vertical, de: a[k].min(b[k]), ate: a[k].max(b[k]) };
            if (q.ate - q.de) * v.scale > vistas::VAO_MM {
                interromper(st, v.id, q);
            } else {
                st.clicks.clear();
                st.toast = Some((tr("O trecho é menor que o vão que ficaria no lugar").to_string(), true));
            }
        }
        c::LOCAL => {
            // o segundo clique de um duplo clique conclui
            if st.clicks.last().is_some_and(|q| (q[0] - m[0]).hypot(q[1] - m[1]) < 0.8) {
                if st.clicks.len() >= 3 {
                    rasgar(st);
                }
                return;
            }
            st.clicks.push(m);
        }
        c::AUX => {
            if st.clicks.is_empty() {
                match aresta_perto(&p, layout::from_sheet(&v, &p, m), 3. / v.scale) {
                    Some((a, b)) => st.clicks = vec![layout::to_sheet(&v, &p, a), layout::to_sheet(&v, &p, b)],
                    None => st.toast = Some((tr("Clique em cima de uma aresta reta da vista").to_string(), true)),
                }
                return;
            }
            let (a, b) = (layout::from_sheet(&v, &p, st.clicks[0]), layout::from_sheet(&v, &p, st.clicks[1]));
            if let Some(id) = vistas::criar_auxiliar(&mut st.d, &mut st.models, v.id, a, b, m) {
                style_new(st, id);
                fim(st, id);
            }
        }
        _ => {
            let Some(modo) = modo(tool) else { return };
            if !st.corte_pronto {
                // o ponto preso no vértice da própria vista; fora dele o clique não vale
                match snap(st, m, Some(v.id)) {
                    Some((vid, s, _)) if vid == v.id => st.clicks.push(s),
                    _ => st.toast = Some((tr("Clique num vértice ou centro da vista selecionada").to_string(), true)),
                }
                return;
            }
            let pts: Vec<V2> = st.clicks.iter().map(|s| layout::from_sheet(&v, &p, *s)).collect();
            let (vertical, lado) = lote::direcao_pelo_cursor(&v, &p, &pts, m);
            if lote::gerar(&mut st.d, &mut st.models, v.id, &pts, modo, vertical, lado).is_empty() {
                st.toast = Some((tr(lote::SEM_PONTOS).to_string(), true));
            }
            fim(st, v.id);
        }
    }
}

/// Prévia do que já foi clicado, na cor do tema.
pub(super) fn guia(painter: &egui::Painter, st: &DwgState, to_scr: &dyn Fn(V2) -> Pos2, m: V2, cor: Color32) {
    let Some(tool) = st.tool.filter(|t| e_daqui(*t)) else { return };
    let mut pts: Vec<Pos2> = st.clicks.iter().map(|q| to_scr(*q)).collect();
    for q in &pts {
        painter.circle_stroke(*q, 3.5, Stroke::new(1.2, cor));
    }
    if tool == c::LOCAL || (tool == c::QUEBRA && pts.len() == 1) || (tool == c::AUX && pts.len() == 2) {
        if tool == c::AUX {
            painter.line_segment([pts[0], pts[1]], Stroke::new(2.5, cor));
            return;
        }
        pts.push(to_scr(m));
        painter.add(egui::Shape::line(pts, Stroke::new(1.2, cor)));
    }
}

/// Campos da vista: interrupção e cortes locais. `sugestao`: o que o automático tiraria.
pub(super) fn painel(ui: &mut egui::Ui, v: &mut View, sugestao: Option<Quebra>) {
    let id = v.id;
    let pode = matches!(v.kind, ViewKind::Standard(_) | ViewKind::Projected { .. } | ViewKind::Camera { .. } | ViewKind::Section { .. });
    if pode && (sugestao.is_some() || !v.quebras.is_empty()) {
        ui.label(RichText::new(tr("Vista interrompida")).strong());
        if v.quebras.is_empty() {
            if ui.button(tr("Interromper no trecho sem detalhe")).on_hover_text(tr("Tira o meio da peça comprida do desenho; as cotas continuam com o comprimento real")).clicked() {
                v.quebras.extend(sugestao);
            }
        } else {
            let mut tirar = None;
            for (i, q) in v.quebras.iter_mut().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr(if q.vertical { "Tirar em Y de" } else { "Tirar em X de" }));
                    ui.add(crate::ui_ext::dv(&mut q.de).speed(1.)).on_hover_text(tr("Começo do trecho tirado, em mm da peça. Ex.: 120"));
                    ui.label(tr("até"));
                    ui.add(crate::ui_ext::dv(&mut q.ate).speed(1.)).on_hover_text(tr("Fim do trecho tirado, em mm da peça. Ex.: 2880"));
                    if ui.small_button("🗑").on_hover_text(tr("Volta a desenhar o trecho")).clicked() {
                        tirar = Some(i);
                    }
                });
            }
            if let Some(i) = tirar {
                v.quebras.remove(i);
            }
        }
    }
    if !v.locais.is_empty() {
        ui.label(RichText::new(tr("Cortes locais")).strong());
        let mut tirar = None;
        for (i, l) in v.locais.iter_mut().enumerate() {
            ui.push_id(("local", id.0, i), |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr("Profundidade"));
                    ui.add(crate::ui_ext::dv(&mut l.profundidade).range(0.0..=1e5).speed(0.5).suffix(" mm")).on_hover_text(tr("Quanto entra a partir da face mais próxima; 0 corta até a metade da peça. Ex.: 20"));
                    if ui.small_button("🗑").on_hover_text(tr("Remover este corte local")).clicked() {
                        tirar = Some(i);
                    }
                });
            });
        }
        if let Some(i) = tirar {
            v.locais.remove(i);
        }
    }
}

/// Desenvolvimento (`FENKRA_DEMO_DWG_VISTAS=1`): sobre a placa de exemplo, corte local na frente e
/// cotas em cadeia e ordenada na superior; a vista da superior fica selecionada, com o painel.
pub(super) fn demo(st: &mut DwgState) {
    if std::env::var("FENKRA_DEMO_DWG_VISTAS").is_err() {
        return;
    }
    let Some(src) = st.d.views.first().map(|v| v.source.clone()) else { return };
    let sheet = st.sheet;
    st.d.views.clear();
    st.d.dims.clear();
    st.d.notes.retain(|n| n.sheet != sheet || n.kind == NoteKind::Text);
    st.d.tables.clear();
    st.d.centers.clear();
    let frente = st.d.add_view(sheet, src.clone(), ViewKind::Standard(Dir::Frente), [110., 210.], 1.);
    let topo = st.d.add_view(sheet, src.clone(), ViewKind::Standard(Dir::Topo), [110., 110.], 1.);
    let p = st.models.proj(&st.d, frente);
    let (lo, hi) = (p.lo, p.hi);
    let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
    vistas::cortar_local(&mut st.d, frente, vec![[lo[0] + 0.1 * w, lo[1] - 0.2 * h], [lo[0] + 0.55 * w, lo[1] - 0.2 * h], [lo[0] + 0.55 * w, hi[1] + 0.2 * h], [lo[0] + 0.1 * w, hi[1] + 0.2 * h]], 0.);
    lote::gerar(&mut st.d, &mut st.models, topo, &[], Modo::Cadeia, false, 1.);
    lote::gerar(&mut st.d, &mut st.models, topo, &[], Modo::Ordenada, true, 1.);
    // a mesma peça, interrompida, ao lado
    let curta = st.d.add_view(sheet, src, ViewKind::Standard(Dir::Topo), [290., 210.], 1.);
    let pc = st.models.proj(&st.d, curta);
    let (a, b) = (pc.lo[0], pc.hi[0]);
    if let Some(v) = st.d.views.iter_mut().find(|v| v.id == curta) {
        v.quebras = vec![Quebra { vertical: false, de: a + 0.3 * (b - a), ate: a + 0.7 * (b - a) }];
    }
    st.sel = Some(frente);
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Os comandos pela mesma entrada da tela: ferramenta armada, cliques na folha e Enter.
    #[test]
    fn os_comandos_respondem_a_cliques_e_enter() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let dir = std::env::temp_dir().join(format!("fenkra_vistas_ui_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("placa.fkp"), fenkra_solidos::example_document().to_json()).unwrap();
        let mut d = Drawing::new("T", Format::A3);
        let s = d.sheets[0].id;
        let v = d.add_view(s, Source { path: "placa.fkp".into(), display_state: String::new(), hidden: vec![] }, ViewKind::Standard(Dir::Topo), [200., 170.], 1.);
        let mut st = DwgState::new(d, Some(dir.join("t.fkd")));
        st.sel = Some(v);
        // sem vértice preso: o snap devolve o próprio clique na vista
        let snap = move |_: &mut DwgState, p: V2, _: Option<Id>| Some((v, p, p));
        let p = st.models.proj(&st.d, v);
        let vista = st.d.view(v).unwrap().clone();
        let na_folha = |q: V2| layout::to_sheet(&vista, &p, q);
        let meio = [(p.lo[0] + p.hi[0]) / 2., (p.lo[1] + p.hi[1]) / 2.];

        // corte local: três pontos e Enter
        st.tool = Some(c::LOCAL);
        for q in [[p.lo[0], p.lo[1]], [meio[0], p.lo[1]], [meio[0], meio[1]]] {
            clique(&mut st, na_folha(q), &snap);
        }
        assert!(terminar(&mut st));
        assert_eq!(st.d.view(v).unwrap().locais.len(), 1);
        assert!(st.tool.is_none(), "nada fica armado depois de concluir");

        // cadeia sem cliques: Enter usa pontas e furos, o clique acima diz o lado
        st.tool = Some(c::CADEIA);
        assert!(terminar(&mut st));
        clique(&mut st, [vista.pos[0], vista.pos[1] + 100.], &snap);
        assert!(!st.d.dims.is_empty());
        assert!(st.d.dims.iter().all(|x| x.kind == DimKind::Horizontal));

        // interrupção por dois cliques
        st.sel = Some(v);
        st.tool = Some(c::QUEBRA);
        clique(&mut st, na_folha([p.lo[0] + 10., meio[1]]), &snap);
        clique(&mut st, na_folha([p.hi[0] - 10., meio[1]]), &snap);
        assert_eq!(st.d.view(v).unwrap().quebras.len(), 1);
        assert!(st.tool.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
