// SPDX-License-Identifier: LGPL-2.1-or-later
//! B498: a explosão própria da vista no painel dela. A conta mora em `fenkra_desenho::explosao`; aqui
//! ficam os passos, as distâncias e a cópia de uma explosão da montagem. O 3D continua montado.

use super::*;
use fenkra_desenho::explosao;
use fenkra_montagem::display::{Explosao, ModoPasso, PassoExplosao};
use fenkra_montagem::NodeKind;

const DIRECOES: [(&str, V3); 6] = [("X", [1., 0., 0.]), ("−X", [-1., 0., 0.]), ("Y", [0., 1., 0.]), ("−Y", [0., -1., 0.]), ("Z", [0., 0., 1.]), ("−Z", [0., 0., -1.])];

fn nome_da_direcao(d: V3) -> String {
    DIRECOES.iter().find(|(_, e)| (0..3).all(|k| (e[k] - d[k]).abs() < 1e-6)).map_or_else(|| crate::app::p3(d, 2), |x| x.0.to_string())
}

/// Afastamento de partida: o tamanho da vista, em número redondo.
fn afastamento(tamanho: f64) -> f64 {
    let t = if tamanho.is_finite() { tamanho } else { 0. };
    (t / 10.).round().max(2.) * 10.
}

/// Seção "Explosão desta vista". `tamanho`: lado maior da vista em mm do modelo, já projetada.
/// Devolve se a origem mudou.
pub(super) fn painel(ui: &mut egui::Ui, v: &mut View, models: &mut Models, tamanho: f64) -> bool {
    let id = v.id;
    let fenkra_desenho::source::Model::Asm(a) = &models.load(&v.source).model else { return false };
    let atual = v.source.explosao();
    let mut nova: Option<Option<Explosao>> = None;
    ui.label(RichText::new(tr("Explosão desta vista")).strong());
    match &atual {
        None => {
            ui.horizontal_wrapped(|ui| {
                let solta = a.nodes.iter().any(|n| !n.fixed && !matches!(n.kind, NodeKind::Group));
                let b = ui.add_enabled(solta, egui::Button::new(tr("Explodir só nesta vista")));
                if b.on_hover_text(tr("Afasta as peças em fila só na folha. O modelo 3D continua montado.")).on_disabled_hover_text(tr("Todas as peças estão fixas: libere uma para poder afastá-la.")).clicked() {
                    nova = Some(Some(explosao::em_fila(a, tr("Explosão da vista"), &format!("{} 1", tr("Passo")), [0., 0., 1.], afastamento(tamanho))));
                }
                if !a.explosoes.is_empty() {
                    ui.menu_button(tr("Copiar da montagem"), |ui| {
                        for e in &a.explosoes {
                            if ui.button(&e.nome).clicked() {
                                nova = Some(Some(e.clone()));
                                ui.close();
                            }
                        }
                    })
                    .response
                    .on_hover_text(tr("Começa por uma explosão salva na montagem. Depois disso as duas são independentes."));
                }
            });
        }
        Some(x) => {
            let mut e = x.explosao.clone();
            let mut tirar = None;
            let mut subir = None;
            for (k, p) in e.passos.iter_mut().enumerate() {
                ui.push_id(("explosao_passo", id.0, k), |ui| {
                    ui.horizontal(|ui| {
                        let mut ligado = !p.suprimido;
                        if ui.checkbox(&mut ligado, "").on_hover_text(tr("Liga ou desliga este passo.")).changed() {
                            p.suprimido = !ligado;
                        }
                        ui.add(egui::TextEdit::singleline(&mut p.nome).desired_width(80.));
                        let mut d = p.modo.dist();
                        if ui.add(crate::ui_ext::dv(&mut d).range(-1e5..=1e5).speed(1.).suffix(" mm")).on_hover_text(tr("Quanto a peça mais distante anda.")).changed() {
                            p.modo.set_dist(d);
                        }
                    });
                    ui.horizontal(|ui| {
                        match &mut p.modo {
                            ModoPasso::Linear { dir, .. } | ModoPasso::Espacado { dir, .. } => {
                                egui::ComboBox::from_id_salt("dir").width(64.).selected_text(nome_da_direcao(*dir)).show_ui(ui, |ui| {
                                    for (nome, d) in DIRECOES {
                                        ui.selectable_value(dir, d, nome);
                                    }
                                });
                            }
                            ModoPasso::Radial { .. } => {
                                ui.label(tr("Radial"));
                            }
                        }
                        // o radial copiado da montagem guarda o eixo dele; os outros dois trocam entre si
                        let fila = matches!(p.modo, ModoPasso::Espacado { .. });
                        if !matches!(p.modo, ModoPasso::Radial { .. }) {
                            let mut f = fila;
                            if ui.checkbox(&mut f, tr("Em fila")).on_hover_text(tr("Espaça as peças por igual até a última. Desligado, todas andam a mesma distância.")).changed() {
                                let (dir, dist) = (p.modo.dir(), p.modo.dist());
                                p.modo = if f { ModoPasso::Espacado { dir, dist } } else { ModoPasso::Linear { dir, dist } };
                            }
                        }
                        if k > 0 && ui.small_button("▲").on_hover_text(tr("Faz este passo antes")).clicked() {
                            subir = Some(k);
                        }
                        if ui.small_button("🗑").on_hover_text(tr("Apagar o passo")).clicked() {
                            tirar = Some(k);
                        }
                    });
                    egui::CollapsingHeader::new(format!("{}: {}", tr("Peças do passo"), p.comps.len())).id_salt("pecas").show(ui, |ui| {
                        for n in a.nodes.iter().filter(|n| !matches!(n.kind, NodeKind::Group)) {
                            let mut dentro = p.comps.contains(&n.id);
                            if ui.checkbox(&mut dentro, &n.name).changed() {
                                if dentro {
                                    p.comps.push(n.id);
                                } else {
                                    p.comps.retain(|c| *c != n.id);
                                }
                            }
                        }
                    });
                });
            }
            if let Some(k) = subir {
                e.mover_passo(k, k - 1);
            }
            if let Some(k) = tirar {
                e.passos.remove(k);
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button(tr("+ Passo")).on_hover_text(tr("Novo passo com uma peça: escolha outras em Peças do passo.")).clicked() {
                    // a primeira peça solta que nenhum passo move ainda
                    let livre = a.nodes.iter().filter(|n| !n.fixed && !matches!(n.kind, NodeKind::Group)).map(|n| n.id).find(|c| !e.passos.iter().any(|p| p.comps.contains(c)));
                    let nome = (1..).map(|k| format!("{} {k}", tr("Passo"))).find(|n| !e.passos.iter().any(|p| p.nome == *n)).unwrap_or_default();
                    e.passos.push(PassoExplosao { nome, comps: livre.into_iter().collect(), modo: ModoPasso::Linear { dir: [0., 0., 1.], dist: afastamento(tamanho) }, suprimido: false });
                }
                ui.checkbox(&mut e.linhas, tr("Linhas de explosão"));
            });
            if ui.button(tr("Voltar a montada")).on_hover_text(tr("Tira a explosão desta vista. As outras vistas e a montagem não mudam.")).clicked() {
                nova = Some(None);
            } else if e != x.explosao {
                nova = Some(Some(e));
            }
            ui.label(RichText::new(tr("Só esta vista abre: o 3D continua montado.")).weak().small());
        }
    }
    let Some(n) = nova else { return false };
    v.source.explodir(n);
    true
}

/// Desenvolvimento (B498): `FENKRA_DEMO_DWG=explosao` põe na folha uma pilha de quatro placas, montada à
/// esquerda e explodida só na vista da direita, com balões pela ordem da árvore e a lista de peças.
pub(super) fn demo(st: &mut DwgState) {
    use fenkra_montagem::{Assembly, Placement};
    let dir = std::env::temp_dir().join("fenkra_demo_explosao");
    let _ = std::fs::create_dir_all(&dir);
    let mut a = Assembly::new("pilha");
    a.itens_pela_arvore = true;
    for k in 0..4 {
        let mut peca = fenkra_solidos::example_document();
        peca.name = format!("Placa {}", k + 1);
        peca.props.pn = format!("PL-{:02}", k + 1);
        peca.props.description = peca.name.clone();
        let _ = std::fs::write(dir.join(format!("placa{k}.fkp")), peca.to_json());
        a.add_component(&format!("Placa {}", k + 1), NodeKind::Part { path: format!("placa{k}.fkp") }, Placement { origin: [0., 0., 10. * k as f64], ..Default::default() }, None);
    }
    let _ = std::fs::write(dir.join("pilha.fka"), a.to_json());
    let src = Source { path: "pilha.fka".into(), display_state: String::new(), hidden: vec![] };
    let mut aberta = src.clone();
    aberta.explodir(Some(explosao::em_fila(&a, tr("Explosão da vista"), &format!("{} 1", tr("Passo")), [0., 0., 1.], 150.)));
    let mut d = Drawing::new("Pilha", Format::A3);
    let folha = d.sheets[0].id;
    let v = d.add_view(folha, aberta, ViewKind::Standard(Dir::Iso), [270., 175.], 0.5);
    d.add_view(folha, src.clone(), ViewKind::Standard(Dir::Iso), [100., 190.], 0.5);
    let t = d.alloc();
    d.tables.push(Table { id: t, sheet: folha, kind: TableKind::Bom, source: src, pos: [30., 110.], level: Default::default(), cfg: Default::default() });
    st.sheet = folha;
    st.d = d;
    st.models = Models::new(Some(dir));
    baloes_ui::rearmar(st);
    if let Err(e) = baloes_ui::confirmar(st) {
        eprintln!("demo explosao: {e}");
    }
    st.sel = Some(v);
    st.props_open = true;
    st.items = None;
}

#[cfg(test)]
mod testes {
    use super::*;

    fn estado(nome: &str) -> (DwgState, std::path::PathBuf, Id) {
        let dir = std::env::temp_dir().join(format!("{nome}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut a = fenkra_montagem::Assembly::new("m");
        for (k, x) in [0., 200.].into_iter().enumerate() {
            let mut p = fenkra_solidos::example_document();
            p.props.pn = format!("PN-{k}");
            std::fs::write(dir.join(format!("p{k}.fkp")), p.to_json()).unwrap();
            a.add_component(&format!("P{k}"), NodeKind::Part { path: format!("p{k}.fkp") }, fenkra_montagem::Placement { origin: [x, 0., 0.], ..Default::default() }, None);
        }
        a.itens_pela_arvore = true;
        std::fs::write(dir.join("m.fka"), a.to_json()).unwrap();
        let mut d = Drawing::new("t", Format::A2);
        let s = d.sheets[0].id;
        let v = d.add_view(s, Source { path: "m.fka".into(), display_state: String::new(), hidden: vec![] }, ViewKind::Standard(Dir::Topo), [300., 200.], 1.);
        let mut st = DwgState::new(d, None);
        st.models = Models::new(Some(dir.clone()));
        (st, dir, v)
    }

    /// Desenhar o painel sem clicar não muda a vista, com e sem explosão.
    #[test]
    fn painel_sem_clique_nao_muda_a_vista() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let (mut st, dir, _) = estado("fenkra_explosao_painel");
        let ctx = egui::Context::default();
        let a = fenkra_montagem::Assembly::from_json(&std::fs::read_to_string(dir.join("m.fka")).unwrap()).unwrap();
        for e in [None, Some(explosao::em_fila(&a, "E", "Passo 1", [1., 0., 0.], 80.))] {
            st.d.views[0].source.explodir(e);
            let antes = st.d.clone();
            let mut mudou = true;
            let mut saida = ctx.run_ui(egui::RawInput::default(), |ui| mudou = painel(ui, &mut st.d.views[0], &mut st.models, 320.));
            saida.textures_delta.clear();
            assert!(!mudou);
            assert_eq!(st.d, antes);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A segunda placa anda 80 mm em X: o balão dela acompanha na folha (escala 1) e o da primeira fica.
    /// Trocar as duas de ordem na árvore troca os números quando se pede Atualizar.
    #[test]
    fn balao_acompanha_a_explosao_e_a_ordem_da_arvore() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let (mut st, dir, v) = estado("fenkra_explosao_baloes");
        let arq = dir.join("m.fka");
        let mut a = fenkra_montagem::Assembly::from_json(&std::fs::read_to_string(&arq).unwrap()).unwrap();
        // distância entre as pontas: 200 montada, 280 explodida (o centro da vista muda, a diferença não)
        let vao = |st: &mut DwgState| {
            baloes_ui::rearmar(st);
            let (_, _, _, c) = baloes_ui::candidatos(st).expect("balões");
            assert_eq!(c.iter().map(|x| x.item.as_str()).collect::<Vec<_>>(), ["1", "2"]);
            c[1].ponta[0] - c[0].ponta[0]
        };
        assert!((vao(&mut st) - 200.).abs() < 1e-6);
        st.d.views.iter_mut().find(|x| x.id == v).unwrap().source.explodir(Some(explosao::em_fila(&a, "E", "Passo 1", [1., 0., 0.], 80.)));
        assert!((vao(&mut st) - 280.).abs() < 1e-6);

        assert_eq!(baloes_ui::confirmar(&mut st), Ok(2));
        let numeros = |st: &DwgState| {
            let mut n: Vec<(String, String)> = st.d.notes.iter().map(|n| (n.balao.as_ref().unwrap().peca.clone(), n.text.clone())).collect();
            n.sort();
            n
        };
        let par = |a: &str, b: &str| vec![("p0.fkp".to_string(), a.to_string()), ("p1.fkp".to_string(), b.to_string())];
        assert_eq!(numeros(&st), par("1", "2"));
        let (p0, p1) = (a.nodes[0].id, a.nodes[1].id);
        a.reorder(p1, Some(p0));
        std::fs::write(&arq, a.to_json()).unwrap();
        assert_eq!(baloes_ui::atualizar(&mut st), Ok(2));
        assert_eq!(numeros(&st), par("2", "1"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
