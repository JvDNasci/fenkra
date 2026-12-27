// SPDX-License-Identifier: LGPL-2.1-or-later
//! B546: painel das camadas do modelo 3D. Mesmo jeito das camadas do desenho (B607): marcar várias e
//! mudar todas de uma vez, guardar e voltar estados. Cada clique vale um passo de desfazer. A regra
//! mora em `fenkra_core::camadas3d`.

use crate::app::{App, Sel};
use crate::i18n::tr;
use crate::paineis::{self, Encaixe, Painel};
use eframe::egui::{self, Rect, RichText, Vec2};
use fenkra_core::camadas3d::{Camadas3d, Mudanca3d};
use fenkra_core::{Document, FeatureKind, Id};
use std::cell::RefCell;

/// Cores prontas (nome, cor). "Padrão" devolve a cor de cada objeto.
const CORES: [(&str, Option<[u8; 3]>); 7] = [
    ("Padrão", None),
    ("Cinza", Some([150, 150, 150])),
    ("Vermelho", Some([215, 40, 40])),
    ("Amarelo", Some([225, 190, 40])),
    ("Verde", Some([0, 140, 60])),
    ("Azul", Some([30, 90, 200])),
    ("Roxo", Some([140, 50, 170])),
];

#[derive(Clone, Default)]
struct Estado {
    filtro: String,
    marcadas: Vec<String>,
    nome: String,
    nome_estado: String,
    erro: String,
}

thread_local! {
    static ABERTO: RefCell<Option<Estado>> = const { RefCell::new(None) };
    static DEMO: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn abrir() {
    ABERTO.with(|e| {
        e.borrow_mut().get_or_insert_with(Estado::default);
    });
}

/// Objeto que entra na camada: comando de sólido vale pelo corpo; sketch e superfície, por si.
fn objeto(d: &Document, id: Id, superficies: &[Id]) -> Option<Id> {
    if d.reference(id).is_some() || d.collectors.iter().any(|c| c.id == id) || superficies.contains(&id) {
        return Some(id);
    }
    d.feature(id).map(|f| if matches!(f.kind, FeatureKind::Sketch(_)) { id } else { f.target })
}

/// Objetos escolhidos agora, sem repetir.
fn escolhidos(app: &App) -> Vec<Id> {
    let varios = app.multi.borrow().clone();
    let ids = match app.sel {
        _ if varios.len() > 1 => varios,
        Sel::Ref(id) | Sel::Collector(id) | Sel::Feature(id) => vec![id],
        _ => vec![],
    };
    let sup: Vec<Id> = app.result.as_ref().map_or(vec![], |r| r.surfaces.iter().map(|s| s.id).collect());
    let mut out: Vec<Id> = vec![];
    for id in ids.into_iter().filter_map(|id| objeto(&app.open.doc, id, &sup)) {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

fn amostra(ui: &mut egui::Ui, cor: Option<[u8; 3]>, sentido: egui::Sense) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(16.), sentido);
    let traco = egui::Stroke::new(1., ui.visuals().weak_text_color());
    match cor {
        Some([a, b, c]) => {
            ui.painter().rect_filled(r.shrink(2.), 2., crate::theme::cor_do_dado([a, b, c]));
        }
        None => {
            ui.painter().line_segment([r.shrink(4.).left_bottom(), r.shrink(4.).right_top()], traco);
        }
    }
    ui.painter().rect_stroke(r.shrink(2.), 2., traco, egui::StrokeKind::Inside);
    resp
}

fn conteudo(ui: &mut egui::Ui, e: &mut Estado, c: &mut Camadas3d, sel: &[Id]) {
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut e.nome).hint_text(tr("nome da camada")).desired_width(150.));
        if ui.button(tr("Criar")).on_hover_text(tr("Cria uma camada vazia; os objetos entram pela seleção")).clicked() {
            match c.criar(&e.nome) {
                Ok(()) => {
                    e.marcadas = vec![e.nome.trim().to_string()];
                    e.nome.clear();
                    e.erro.clear();
                }
                Err(m) => e.erro = m,
            }
        }
        let uma = e.marcadas.len() == 1;
        if ui.add_enabled(uma, egui::Button::new(tr("Renomear"))).on_hover_text(tr("Dá o nome digitado à camada marcada")).clicked() {
            match c.renomear(&e.marcadas[0], &e.nome) {
                Ok(()) => {
                    e.marcadas = vec![e.nome.trim().to_string()];
                    e.nome.clear();
                    e.erro.clear();
                }
                Err(m) => e.erro = m,
            }
        }
    });
    if !e.erro.is_empty() {
        ui.label(RichText::new(crate::i18n::tr_msg(&e.erro).to_string()).color(crate::theme::st_warn()));
    }
    if c.lista.is_empty() {
        ui.label(RichText::new(tr("Camadas juntam corpos, sketches e referências para esconder, travar ou colorir de uma vez.")).weak());
        return;
    }
    // desfazer pode ter tirado uma camada marcada
    e.marcadas.retain(|n| c.lista.iter().any(|x| x.nome == *n));
    ui.add(egui::TextEdit::singleline(&mut e.filtro).hint_text(tr("filtrar pelo nome")).desired_width(f32::INFINITY));
    let visiveis = c.filtrar(&e.filtro);
    ui.horizontal(|ui| {
        if ui.small_button(tr("Marcar todas")).clicked() {
            e.marcadas = visiveis.clone();
        }
        if ui.small_button(tr("Nenhuma")).clicked() {
            e.marcadas.clear();
        }
    });
    for x in c.lista.iter().filter(|x| visiveis.contains(&x.nome)) {
        ui.horizontal(|ui| {
            let mut on = e.marcadas.contains(&x.nome);
            if ui.checkbox(&mut on, x.nome.as_str()).changed() {
                if on {
                    e.marcadas.push(x.nome.clone());
                } else {
                    e.marcadas.retain(|n| *n != x.nome);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                amostra(ui, x.cor, egui::Sense::hover());
                let n = c.do_objeto.iter().filter(|o| o.1 == x.nome).count();
                let mut marcas = vec![n.to_string()];
                if !x.ligada {
                    marcas.push(tr("desligada").into());
                }
                if x.travada {
                    marcas.push(tr("travada").into());
                }
                ui.label(RichText::new(marcas.join(" · ")).weak().small());
            });
        });
    }
    ui.separator();
    ui.label(RichText::new(format!("{}: {}", tr("Editar as marcadas"), e.marcadas.len())).strong());
    let mut m = Mudanca3d::default();
    let mut apagar = false;
    ui.add_enabled_ui(!e.marcadas.is_empty(), |ui| {
        ui.horizontal_wrapped(|ui| {
            for (nome, cor) in CORES {
                if amostra(ui, cor, egui::Sense::click()).on_hover_text(tr(nome)).clicked() {
                    m.cor = Some(cor);
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (rotulo, dica, v) in [("Ligar", "Mostra as camadas", true), ("Desligar", "Esconde as camadas", false)] {
                if ui.small_button(tr(rotulo)).on_hover_text(tr(dica)).clicked() {
                    m.ligada = Some(v);
                }
            }
            for (rotulo, dica, v) in [("Travar", "Os objetos aparecem mas não se escolhem", true), ("Destravar", "Os objetos voltam a ser escolhidos", false)] {
                if ui.small_button(tr(rotulo)).on_hover_text(tr(dica)).clicked() {
                    m.travada = Some(v);
                }
            }
            apagar = ui.small_button(tr("Apagar")).on_hover_text(tr("Apaga as camadas; os objetos ficam na peça")).clicked();
        });
    });
    if m != Mudanca3d::default() {
        c.editar(&e.marcadas, &m);
    }
    if apagar {
        c.apagar(&e.marcadas);
    }
    ui.separator();
    ui.label(RichText::new(format!("{}: {}", tr("Objetos selecionados"), sel.len())).strong());
    ui.horizontal(|ui| {
        let destino = (!sel.is_empty() && e.marcadas.len() == 1).then(|| e.marcadas[0].clone());
        let r = ui.add_enabled(destino.is_some(), egui::Button::new(tr("Pôr na camada marcada")));
        if r.on_disabled_hover_text(tr("Selecione objetos na árvore ou no 3D e marque uma camada só")).clicked() {
            c.mover_para(sel, destino.as_deref().unwrap_or_default());
        }
        if ui.add_enabled(sel.iter().any(|id| c.da(*id).is_some()), egui::Button::new(tr("Tirar da camada"))).clicked() {
            c.mover_para(sel, "");
        }
    });
    ui.separator();
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut e.nome_estado).hint_text(tr("nome do estado")).desired_width(130.));
        if ui.add_enabled(!e.nome_estado.trim().is_empty(), egui::Button::new(tr("Guardar estado"))).on_hover_text(tr("Guarda como estão as camadas agora, para voltar depois")).clicked() {
            c.guardar_estado(e.nome_estado.trim());
            e.nome_estado.clear();
        }
    });
    let mut volta = None;
    ui.horizontal_wrapped(|ui| {
        for x in &c.estados {
            if ui.button(&x.nome).on_hover_text(tr("Volta as camadas a este estado")).clicked() {
                volta = Some(x.nome.clone());
            }
        }
    });
    if let Some(n) = volta {
        c.aplicar_estado(&n);
    }
}

pub fn painel(app: &mut App, ctx: &egui::Context, area: Rect) {
    demo(app);
    if app.in_asm() || app.settings.bench == crate::settings::Bench::Desenho {
        return;
    }
    let Some(mut e) = ABERTO.with(|e| e.borrow_mut().take()) else { return };
    let cfg = Painel { nome: "camadas3d".into(), titulo: tr("Camadas do modelo").to_string(), padrao: paineis::abaixo_do_cubo(area, 300.), largura: 300., redimensiona: false };
    let posicao = app.settings.painel("camadas3d", Encaixe::Direita);
    let sel = escolhidos(app);
    let mut novas = app.open.doc.camadas3d.clone();
    let mut fechar = false;
    let saida = paineis::mostrar(ctx, area, &cfg, posicao, |ui| {
        egui::ScrollArea::vertical().max_height(area.height() - 90.).show(ui, |ui| conteudo(ui, &mut e, &mut novas, &sel));
        fechar = ui.button(tr("Fechar")).clicked();
    });
    if let Some(p) = saida.movido {
        app.settings.guardar_painel("camadas3d", p);
    }
    if novas != app.open.doc.camadas3d {
        let antes = app.open.doc.clone();
        app.open.doc.camadas3d = novas;
        app.push_undo_pub(antes);
        app.scene_dirty = true;
    }
    if !fechar {
        ABERTO.with(|x| *x.borrow_mut() = Some(e));
    }
}

/// Desenvolvimento: `FENKRA_DEMO_CAMADAS3D=cor|desligada` põe o corpo da peça aberta numa camada azul
/// (`desligada`: e a apaga da tela) e abre o painel.
fn demo(app: &mut App) {
    let Ok(modo) = std::env::var("FENKRA_DEMO_CAMADAS3D") else { return };
    if app.open.doc.features.is_empty() || DEMO.replace(true) {
        return;
    }
    let c = &mut app.open.doc.camadas3d;
    let nomes = ["Peça".to_string(), "Apoio".to_string()];
    for n in &nomes {
        let _ = c.criar(n);
    }
    c.mover_para(&[app.open.doc.active_collector], &nomes[0]);
    c.editar(&nomes[..1], &Mudanca3d { cor: Some(Some([30, 90, 200])), ligada: Some(modo != "desligada"), travada: None });
    ABERTO.with(|e| *e.borrow_mut() = Some(Estado { marcadas: nomes.to_vec(), ..Default::default() }));
    app.scene_dirty = true;
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn painel_desenha_sem_mudar_as_camadas() {
        let mut c = Camadas3d::default();
        c.criar("Apoio").unwrap();
        c.mover_para(&[Id(7)], "Apoio");
        c.guardar_estado("tudo");
        let antes = c.clone();
        let mut e = Estado { marcadas: vec!["Apoio".into(), "já apagada".into()], ..Default::default() };
        let ctx = egui::Context::default();
        let mut saida = ctx.run_ui(Default::default(), |ui| conteudo(ui, &mut e, &mut c, &[Id(7)]));
        saida.textures_delta.clear();
        assert_eq!(c, antes);
        assert_eq!(e.marcadas, ["Apoio"]);
    }

    #[test]
    fn comando_de_solido_vale_pelo_corpo_e_sketch_por_si() {
        let d = fenkra_solidos::example_document();
        let corpo = d.active_collector;
        let sk = d.features.iter().find(|f| matches!(f.kind, FeatureKind::Sketch(_))).unwrap().id;
        let solido = d.features.iter().find(|f| matches!(f.kind, FeatureKind::Extrude(_))).unwrap().id;
        assert_eq!(objeto(&d, sk, &[]), Some(sk));
        assert_eq!(objeto(&d, solido, &[]), Some(corpo));
        assert_eq!(objeto(&d, corpo, &[]), Some(corpo));
        assert_eq!(objeto(&d, Id(999_999), &[]), None);
    }

    #[test]
    fn camada_travada_sai_da_selecao_e_desligada_sai_da_tela() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        use crate::picking::{pick, Filter};
        let mut d = fenkra_solidos::example_document();
        let r = fenkra_solidos::recompute(&d);
        let cam = crate::render::Camera { dist: 400., ..Default::default() };
        let rect = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800., 600.));
        let f = Filter { faces: true, edges: true, vertices: true, planes: false, hidden_env: false, exclude_sketch: None, fantasma: None, planos_origem: true, planos_ref: true };
        // uma varredura da tela acha a peça em algum ponto
        let achou = |d: &Document| (0..800).step_by(40).any(|x| (0..600).step_by(40).any(|y| pick(&r, d, &cam, rect, egui::pos2(x as f32, y as f32), &f).is_some()));
        assert!(achou(&d));
        let corpo = d.active_collector;
        d.camadas3d.criar("Peça").unwrap();
        d.camadas3d.mover_para(&[corpo], "Peça");
        assert!(achou(&d), "entrar na camada não muda nada");
        let nome = ["Peça".to_string()];
        d.camadas3d.editar(&nome, &Mudanca3d { travada: Some(true), ..Default::default() });
        assert!(!achou(&d));
        assert!(d.corpo_mostrado(&d.collectors[0]), "travada continua à vista");
        d.camadas3d.editar(&nome, &Mudanca3d { travada: Some(false), ligada: Some(false), ..Default::default() });
        assert!(!achou(&d));
        // só exibição: a massa é a mesma
        let r2 = fenkra_solidos::recompute(&d);
        assert_eq!(r.bodies[0].mass.volume, r2.bodies[0].mass.volume);
    }

    #[test]
    fn textos_tem_traducao() {
        let mut faltam: Vec<&str> = CORES.iter().map(|c| c.0).filter(|t| !crate::i18n::tem_traducao(t)).collect();
        let fonte = include_str!("camadas3d_ui.rs");
        let mut resto = &fonte[..fonte.find("#[cfg(test)]").unwrap()];
        while let Some(i) = resto.find("tr(\"") {
            let depois = &resto[i + 4..];
            let fim = depois.find('"').unwrap();
            if !crate::i18n::tem_traducao(&depois[..fim]) {
                faltam.push(&depois[..fim]);
            }
            resto = &depois[fim..];
        }
        assert!(faltam.is_empty(), "sem tradução: {faltam:?}");
    }
}
