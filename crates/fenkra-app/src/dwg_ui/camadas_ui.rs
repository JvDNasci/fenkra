// SPDX-License-Identifier: LGPL-2.1-or-later
//! B607: gerenciador de camadas, camada do objeto escolhido, destaque de peça numa vista e formato
//! próprio de folha.
//!
//! Cada botão muda o desenho de uma vez só, e o desfazer do desenho guarda o estado de antes inteiro:
//! uma ação em dez camadas volta com um passo.

use super::*;
use fenkra_desenho::camadas::TipoTraco;
use fenkra_desenho::camadas_desenho::{self as cd, Mudanca};

/// Cores de traço oferecidas (nome, cor no papel).
pub(super) const CORES: [(&str, Option<[u8; 3]>); 8] = [
    ("Padrão", None),
    ("Preto", Some([0, 0, 0])),
    ("Cinza", Some([150, 150, 150])),
    ("Vermelho", Some([215, 40, 40])),
    ("Laranja", Some([220, 120, 0])),
    ("Verde", Some([0, 140, 60])),
    ("Azul", Some([30, 90, 200])),
    ("Roxo", Some([140, 50, 170])),
];
pub(super) const ESPESSURAS: [f64; 7] = [0.13, 0.18, 0.25, 0.35, 0.5, 0.7, 1.0];

#[derive(Default)]
pub struct Estado {
    filtro: String,
    escolhidas: Vec<String>,
    nome_estado: String,
}

pub(super) fn amostra(ui: &mut egui::Ui, cor: Option<[u8; 3]>) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(12.), egui::Sense::hover());
    // a cor é a do papel: a amostra vai sobre branco, como na folha
    ui.painter().rect_filled(r, 2., Color32::WHITE);
    let [a, b, c] = cor.unwrap_or([0, 0, 0]);
    ui.painter().rect_filled(r.shrink(2.), 1., Color32::from_rgb(a, b, c));
}

/// Seção "Camadas" no painel do desenho.
pub(super) fn gerenciador(ui: &mut egui::Ui, st: &mut DwgState) {
    let e = &mut st.camadas;
    let d = &mut st.d;
    egui::CollapsingHeader::new(tr("Camadas")).id_salt("camadas_desenho").default_open(!e.escolhidas.is_empty()).show(ui, |ui| {
        if d.camadas.is_empty() {
            ui.label(RichText::new(tr("O desenho ainda não usa camadas.")).weak().small());
            if ui.button(tr("Usar camadas")).on_hover_text(tr("Cria as camadas de partida; cada linha, cota e nota entra na sua")).clicked() {
                cd::garantir_padrao(d);
            }
            return;
        }
        ui.add(egui::TextEdit::singleline(&mut e.filtro).hint_text(tr("filtrar pelo nome")).desired_width(f32::INFINITY));
        let visiveis = cd::filtrar(d, &e.filtro);
        ui.horizontal(|ui| {
            if ui.small_button(tr("Marcar todas")).clicked() {
                e.escolhidas = visiveis.clone();
            }
            if ui.small_button(tr("Nenhuma")).clicked() {
                e.escolhidas.clear();
            }
        });
        for c in d.camadas.iter().filter(|c| visiveis.contains(&c.nome)) {
            ui.horizontal(|ui| {
                let mut on = e.escolhidas.contains(&c.nome);
                let nome = tr(&c.nome).to_string();
                if ui.checkbox(&mut on, nome).changed() {
                    if on {
                        e.escolhidas.push(c.nome.clone());
                    } else {
                        e.escolhidas.retain(|x| x != &c.nome);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut marcas = vec![];
                    if !c.ligada {
                        marcas.push(tr("desligada"));
                    }
                    if c.travada {
                        marcas.push(tr("travada"));
                    }
                    if !c.imprime {
                        marcas.push(tr("não imprime"));
                    }
                    ui.label(RichText::new(marcas.join(" · ")).weak().small());
                    if let Some(w) = c.estilo.espessura {
                        ui.label(RichText::new(format!("{} mm", st_num(w))).weak().small());
                    }
                    amostra(ui, c.estilo.cor);
                });
            });
        }
        let n = e.escolhidas.len();
        ui.separator();
        ui.label(RichText::new(format!("{}: {n}", tr("Editar as marcadas"))).strong());
        let mut m = Mudanca::default();
        ui.add_enabled_ui(n > 0, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (nome, cor) in CORES {
                    let r = ui.scope(|ui| amostra(ui, cor)).response.interact(egui::Sense::click()).on_hover_text(tr(nome));
                    if r.clicked() {
                        m.cor = Some(cor);
                    }
                }
            });
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("cam_esp").width(90.).selected_text(tr("Espessura")).show_ui(ui, |ui| {
                    if ui.selectable_label(false, tr("Padrão")).clicked() {
                        m.espessura = Some(None);
                    }
                    for w in ESPESSURAS {
                        if ui.selectable_label(false, format!("{} mm", st_num(w))).clicked() {
                            m.espessura = Some(Some(w));
                        }
                    }
                });
                egui::ComboBox::from_id_salt("cam_tipo").width(110.).selected_text(tr("Tipo de linha")).show_ui(ui, |ui| {
                    if ui.selectable_label(false, tr("Padrão")).clicked() {
                        m.tipo = Some(None);
                    }
                    for t in TipoTraco::TODOS {
                        if ui.selectable_label(false, tr(t.label())).clicked() {
                            m.tipo = Some(Some(t));
                        }
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                for (rotulo, dica, ligar) in [("Ligar", "Mostra as camadas", true), ("Desligar", "Esconde as camadas", false)] {
                    if ui.small_button(tr(rotulo)).on_hover_text(tr(dica)).clicked() {
                        m.ligada = Some(ligar);
                    }
                }
                for (rotulo, dica, v) in [("Travar", "Os objetos aparecem mas não se escolhem", true), ("Destravar", "Os objetos voltam a ser escolhidos", false)] {
                    if ui.small_button(tr(rotulo)).on_hover_text(tr(dica)).clicked() {
                        m.travada = Some(v);
                    }
                }
                for (rotulo, dica, v) in [("Imprimir", "Sai no PDF, no DXF e no DWG", true), ("Não imprimir", "Aparece na tela e fica fora dos arquivos", false)] {
                    if ui.small_button(tr(rotulo)).on_hover_text(tr(dica)).clicked() {
                        m.imprime = Some(v);
                    }
                }
            });
        });
        if m != Mudanca::default() {
            cd::editar(d, &e.escolhidas, &m);
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut e.nome_estado).hint_text(tr("nome do estado")).desired_width(130.));
            if ui.add_enabled(!e.nome_estado.trim().is_empty(), egui::Button::new(tr("Guardar estado"))).on_hover_text(tr("Guarda como estão as camadas agora, para voltar depois")).clicked() {
                cd::guardar_estado(d, e.nome_estado.trim());
                e.nome_estado.clear();
            }
        });
        let mut aplicar = None;
        ui.horizontal_wrapped(|ui| {
            for x in &d.estados_camadas {
                if ui.button(&x.nome).on_hover_text(tr("Volta as camadas a este estado")).clicked() {
                    aplicar = Some(x.nome.clone());
                }
            }
        });
        if let Some(n) = aplicar {
            cd::aplicar_estado(d, &n);
        }
    });
}

/// Número curto para espessuras ("0,25").
pub(super) fn st_num(v: f64) -> String {
    format!("{v}").replace('.', ",")
}

/// Camada do objeto selecionado (só quando o desenho usa camadas).
pub(super) fn camada_do_objeto(ui: &mut egui::Ui, d: &mut Drawing, id: Id) {
    if d.camadas.is_empty() {
        return;
    }
    let atual = d.camada_do_item.iter().find(|x| x.0 == id).map(|x| x.1.clone()).unwrap_or_default();
    let mut nova = atual.clone();
    ui.horizontal(|ui| {
        ui.label(tr("Camada"));
        let texto = if atual.is_empty() { tr("automática").to_string() } else { tr(&atual).to_string() };
        egui::ComboBox::from_id_salt(("camada_obj", id.0)).selected_text(texto).show_ui(ui, |ui| {
            ui.selectable_value(&mut nova, String::new(), tr("automática"));
            for c in &d.camadas {
                ui.selectable_value(&mut nova, c.nome.clone(), tr(&c.nome));
            }
        });
    });
    if nova != atual {
        cd::mover_para(d, &[id], &nova);
    }
}

/// Destaque de peça na vista de conjunto.
pub(super) fn destaque(ui: &mut egui::Ui, st: &mut DwgState, id: Id) {
    let Some(v) = st.d.views.iter().find(|v| v.id == id) else { return };
    let comps = st.models.componentes(&v.source);
    let comps: Vec<(u64, String)> = comps.into_iter().filter(|c| !v.source.hidden.contains(&c.0)).collect();
    let Some(v) = st.d.views.iter_mut().find(|v| v.id == id) else { return };
    if comps.len() < 2 {
        return;
    }
    let marcadas: Vec<u64> = v.aparencia.pecas.iter().map(|p| p.componente).collect();
    egui::ComboBox::from_id_salt(("destaque_vista", id.0)).width(ui.available_width() - 4.).selected_text(tr("★ Destacar peça nesta vista")).show_ui(ui, |ui| {
        for (c, nome) in &comps {
            if ui.selectable_label(marcadas.contains(c), nome).on_hover_text(tr("A peça fica com linha grossa e o resto em cinza fino, só nesta vista")).clicked() {
                cd::destacar_peca(v, *c);
            }
        }
    });
    if !marcadas.is_empty() {
        let nomes: Vec<&str> = comps.iter().filter(|c| marcadas.contains(&c.0)).map(|c| c.1.as_str()).collect();
        ui.label(RichText::new(format!("{}: {}", tr("Em destaque"), nomes.join(", "))).small());
        if ui.small_button(tr("Tirar destaque")).clicked() {
            cd::tirar_destaque(v);
        }
    }
}

/// Medidas do tamanho próprio, quando é o formato escolhido.
pub(super) fn formato_proprio(ui: &mut egui::Ui, f: &mut Format) {
    let mm = |v: u32| v as f64 / 10.;
    match *f {
        Format::Personalizado(w, h) => {
            let (mut a, mut b) = (mm(w), mm(h));
            ui.horizontal(|ui| {
                let dica = tr("Lados do papel em milímetros; o maior fica deitado, e Retrato o põe em pé");
                ui.add(crate::ui_ext::dv(&mut a).range(50.0..=5000.).speed(1.).suffix(" ×").dica(dica));
                ui.add(crate::ui_ext::dv(&mut b).range(50.0..=5000.).speed(1.).suffix(" mm").dica(dica));
            });
            if (a, b) != (mm(w), mm(h)) {
                *f = Format::personalizado(a, b);
            }
        }
        atual => {
            if ui.small_button(tr("Tamanho próprio")).on_hover_text(tr("Digite as medidas do papel")).clicked() {
                let [w, h] = atual.size();
                *f = Format::personalizado(w, h);
            }
        }
    }
}

/// Desenvolvimento (B607): `FENKRA_DEMO_DWG=camadas` abre o gerenciador sobre o desenho de exemplo;
/// `destaque` monta um conjunto de cinco placas com a do meio em destaque.
pub fn demo(st: &mut DwgState, modo: &str) {
    if modo == "camadas" {
        cd::garantir_padrao(&mut st.d);
        st.camadas.escolhidas = vec!["Cotas".into(), "Anotações".into(), "Ocultas".into()];
        let azul = Mudanca { cor: Some(Some([30, 90, 200])), espessura: Some(Some(0.35)), ..Default::default() };
        cd::editar(&mut st.d, &st.camadas.escolhidas, &azul);
        st.props_open = true;
        st.sel = None;
        return;
    }
    use fenkra_montagem::{Assembly, NodeKind, Placement};
    let dir = std::env::temp_dir().join("fenkra_demo_destaque");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("placa.fkp"), fenkra_solidos::example_document().to_json());
    let mut a = Assembly::new("conjunto");
    let mut ids = vec![];
    for k in 0..5 {
        let onde = Placement { origin: [135. * k as f64, 0., 0.], ..Default::default() };
        ids.push(a.add_component(&format!("Placa {}", k + 1), NodeKind::Part { path: "placa.fkp".into() }, onde, None).0);
    }
    let _ = std::fs::write(dir.join("conjunto.fka"), a.to_json());
    let src = Source { path: "conjunto.fka".into(), display_state: String::new(), hidden: vec![] };
    let mut d = Drawing::new("Conjunto", Format::A3);
    let folha = d.sheets[0].id;
    let topo = d.add_view(folha, src.clone(), ViewKind::Standard(Dir::Topo), [210., 200.], 0.5);
    let frente = d.add_view(folha, src, ViewKind::Standard(Dir::Frente), [210., 130.], 0.5);
    for v in d.views.iter_mut().filter(|v| v.id == topo || v.id == frente) {
        cd::destacar_peca(v, ids[2]);
    }
    st.sheet = folha;
    st.d = d;
    st.models = fenkra_desenho::source::Models::new(Some(dir));
    st.sel = Some(topo);
    st.items = None;
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn painel_de_camadas_e_formato_desenham_sem_mudar_o_desenho() {
        let mut st = DwgState::new(Drawing::new("D", Format::A3), None);
        cd::garantir_padrao(&mut st.d);
        st.camadas.escolhidas = st.d.camadas.iter().map(|c| c.nome.clone()).collect();
        let antes = st.d.clone();
        let ctx = egui::Context::default();
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(340., 900.))), ..Default::default() };
        let mut saida = ctx.run_ui(raw, |ui| {
            gerenciador(ui, &mut st);
            let mut f = Format::A2;
            formato_proprio(ui, &mut f);
            assert_eq!(f, Format::A2);
        });
        saida.textures_delta.clear();
        assert_eq!(st.d, antes);
    }

    #[test]
    fn textos_das_camadas_tem_traducao() {
        crate::i18n::set_english(true);
        let fonte = include_str!("camadas_ui.rs");
        let mut resto = &fonte[..fonte.find("#[cfg(test)]").unwrap()];
        let mut faltam = vec![];
        while let Some(i) = resto.find("tr(\"") {
            let depois = &resto[i + 4..];
            let fim = depois.find('"').unwrap();
            faltam.push(&depois[..fim]);
            resto = &depois[fim..];
        }
        faltam.extend(CORES.iter().map(|c| c.0));
        faltam.extend(cd::PADRAO);
        faltam.extend(TipoTraco::TODOS.iter().map(|t| t.label()));
        faltam.extend(["Ligar", "Mostra as camadas", "Desligar", "Esconde as camadas", "Travar", "Os objetos aparecem mas não se escolhem", "Destravar", "Os objetos voltam a ser escolhidos", "Imprimir", "Sai no PDF, no DXF e no DWG", "Não imprimir", "Aparece na tela e fica fora dos arquivos"]);
        faltam.retain(|t| !crate::i18n::tem_traducao(t));
        crate::i18n::set_english(false);
        assert!(faltam.is_empty(), "sem tradução: {faltam:?}");
    }
}
