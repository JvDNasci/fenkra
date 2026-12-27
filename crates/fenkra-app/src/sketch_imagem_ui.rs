// SPDX-License-Identifier: LGPL-2.1-or-later
//! Imagem de referência no editor do sketch: painel, desenho atrás das curvas, alças e calibração por
//! uma medida conhecida (ADR 0154). A geometria está em `fenkra_core::sketch_imagem`, e a leitura do
//! arquivo em `sketch_imagem_arquivo`.

use crate::app::App;
use crate::i18n::tr;
use crate::sketch_ui::{Tool, View};
use crate::{sketch_imagem_arquivo as arquivo, ui_ext::dv};
use eframe::egui::{self, Color32, Pos2, RichText, Stroke};
use fenkra_core::sketch_imagem::{ImagemEmbutida, ImagemSketch, LARGURA};

type P = [f64; 2];

/// Largura com que a imagem entra, em mm, antes de calibrar.
const LARGURA_INICIAL: f64 = 200.;
/// Raio de captura das alças, em pixels.
const PEGA: f32 = 9.;

/// Medida em andamento: os pontos já clicados e a distância real digitada.
#[derive(Clone, Default, Debug)]
pub struct Calibra {
    pub pontos: Vec<P>,
    pub texto: String,
}

/// Alça em arraste, com a imagem como estava no começo.
struct Arrasto {
    /// 0 a 3: cantos, na ordem de `ImagemSketch::cantos`; 4: o meio, que move
    alca: usize,
    inicio: ImagemSketch,
    de: P,
}

/// Estado do editor: nada disso vai para o documento.
#[derive(Default)]
pub struct Estado {
    pub calibra: Option<Calibra>,
    arrasto: Option<Arrasto>,
    textura: Option<(ImagemEmbutida, Result<egui::TextureHandle, &'static str>)>,
}

impl Estado {
    /// Esc: desiste da medida. Devolve false se não havia medida.
    pub fn cancela(&mut self) -> bool {
        self.calibra.take().is_some()
    }
}

/// Alças no plano: os quatro cantos e o meio.
fn alcas(i: &ImagemSketch) -> [P; 5] {
    let [a, b, c, d] = i.cantos();
    [a, b, c, d, i.ponto(0.5, 0.5)]
}

/// A imagem depois de levar a alça de `de` até `ate`. O canto escala em torno do canto oposto.
fn arrastada(a: &Arrasto, ate: P) -> ImagemSketch {
    let mut i = a.inicio.clone();
    if a.alca == 4 {
        i.pos = [i.pos[0] + ate[0] - a.de[0], i.pos[1] + ate[1] - a.de[1]];
        return i;
    }
    let cantos = i.cantos();
    let (canto, fixo) = (cantos[a.alca], cantos[(a.alca + 2) % 4]);
    let d = [canto[0] - fixo[0], canto[1] - fixo[1]];
    // o canto anda pela diagonal: a proporção não muda
    let andou = (ate[0] - a.de[0]) * d[0] + (ate[1] - a.de[1]) * d[1];
    let k = 1. + andou / (d[0] * d[0] + d[1] * d[1]).max(1e-12);
    // fora da faixa de tamanho a imagem fica como estava no começo do arraste
    if i.escala(fixo, k).is_ok() {
        i.calibrada = false;
    }
    i
}

fn textura<'a>(e: &'a mut Estado, ctx: &egui::Context, i: &ImagemSketch) -> &'a Result<egui::TextureHandle, &'static str> {
    if !e.textura.as_ref().is_some_and(|t| t.0.mesma(&i.dados)) {
        let r = i.dados.bytes().ok_or(arquivo::ESTRAGADA).and_then(|b| arquivo::abre(&b)).map(|img| {
            // projeto editado por fora pode trazer imagem maior que a textura aceita
            let l = arquivo::LADO_GUARDADO;
            let cabe = if img.width() > l || img.height() > l { img.thumbnail(l, l) } else { img };
            let img = cabe.to_rgba8();
            let cor = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
            ctx.load_texture("sk_imagem_referencia", cor, egui::TextureOptions::LINEAR)
        });
        e.textura = Some((i.dados.clone(), r));
    }
    &e.textura.as_ref().expect("textura gravada acima").1
}

/// A imagem em quadrados pequenos: na perspectiva, dois triângulos só a entortariam.
fn malha(v: &View, i: &ImagemSketch, id: egui::TextureId) -> egui::Mesh {
    const N: u32 = 12;
    let alfa = (255. * (1. - i.transparencia.clamp(0., 1.))).round() as u8;
    let mut m = egui::Mesh::with_texture(id);
    for l in 0..=N {
        for c in 0..=N {
            let (x, y) = (f64::from(c) / f64::from(N), f64::from(l) / f64::from(N));
            m.vertices.push(egui::epaint::Vertex { pos: v.to_screen(i.ponto(x, y)), uv: Pos2::new(x as f32, 1. - y as f32), color: Color32::from_white_alpha(alfa) });
        }
    }
    let fora = |k: u32| m.vertices[k as usize].pos.x < -9e3;
    let mut tri = vec![];
    for l in 0..N {
        for c in 0..N {
            let a = l * (N + 1) + c;
            let q = [a, a + 1, a + N + 2, a + N + 1];
            // canto atrás da câmera: o quadrado não se desenha
            if !q.iter().any(|k| fora(*k)) {
                tri.extend([q[0], q[1], q[2], q[0], q[2], q[3]]);
            }
        }
    }
    m.indices = tri;
    m
}

/// Desenha a imagem e cuida das alças e da medida. Devolve `true` quando o mouse é dela, e a ferramenta
/// do sketch não age.
pub fn overlay(app: &mut App, ui: &egui::Ui, painter: &egui::Painter, v: &View, resp: &egui::Response) -> bool {
    let vars = app.vars();
    let Some(edit) = app.sketch.as_mut() else { return false };
    let sketch = edit.feature;
    let Some(img) = app.open.doc.imagem_sketch(sketch).cloned() else {
        edit.imagem = Estado::default();
        return false;
    };
    if !img.visivel {
        edit.imagem.calibra = None;
        edit.imagem.arrasto = None;
        return false;
    }
    let selecionar = edit.tool == Tool::Select;
    let est = &mut edit.imagem;
    if let Ok(t) = textura(est, ui.ctx(), &img) {
        painter.add(egui::Shape::mesh(malha(v, &img, t.id())));
    }
    let cor = crate::theme::accent(ui.visuals());
    let mouse = resp.hover_pos();
    if est.calibra.is_some() {
        est.arrasto = None;
        mede(app, ui, painter, v, resp, &img, &vars);
        return true;
    }
    if img.travada || !selecionar {
        est.arrasto = None;
        return false;
    }
    let pts = alcas(&img).map(|p| v.to_screen(p));
    painter.add(egui::Shape::closed_line(pts[..4].to_vec(), Stroke::new(1., cor)));
    let sobre = mouse.and_then(|m| (0..5).find(|k| pts[*k].distance(m) < PEGA));
    let acesa = est.arrasto.as_ref().map(|a| a.alca).or(sobre);
    for (k, p) in pts.iter().enumerate() {
        let r = if acesa == Some(k) { 6. } else { 4.5 };
        painter.rect(egui::Rect::from_center_size(*p, egui::vec2(2. * r, 2. * r)), 1., if acesa == Some(k) { cor } else { ui.visuals().panel_fill }, Stroke::new(1.4, cor), egui::StrokeKind::Middle);
    }
    match acesa {
        Some(4) => ui.ctx().set_cursor_icon(egui::CursorIcon::Move),
        Some(k) => ui.ctx().set_cursor_icon(if k % 2 == 0 { egui::CursorIcon::ResizeNeSw } else { egui::CursorIcon::ResizeNwSe }),
        None => {}
    }
    if resp.drag_started_by(egui::PointerButton::Primary) {
        if let Some(o) = ui.input(|i| i.pointer.press_origin()) {
            if let (Some(alca), Some(de)) = ((0..5).find(|k| pts[*k].distance(o) < PEGA), v.to_uv(o)) {
                est.arrasto = Some(Arrasto { alca, inicio: img.clone(), de });
            }
        }
    }
    let Some(a) = &est.arrasto else { return sobre.is_some() };
    if let Some(ate) = resp.interact_pointer_pos().or(mouse).and_then(|m| v.to_uv(m)) {
        let nova = arrastada(a, ate);
        if let Some(i) = app.open.doc.imagem_sketch_mut(sketch) {
            *i = nova;
        }
    }
    if !resp.dragged_by(egui::PointerButton::Primary) {
        est.arrasto = None;
    }
    true
}

/// Os dois cliques e o campo da distância real.
fn mede(app: &mut App, ui: &egui::Ui, painter: &egui::Painter, v: &View, resp: &egui::Response, img: &ImagemSketch, vars: &std::collections::HashMap<String, f64>) {
    let cor = crate::theme::accent(ui.visuals());
    let Some(cal) = app.sketch.as_mut().and_then(|e| e.imagem.calibra.as_mut()) else { return };
    let mut aviso = None;
    let mouse = resp.hover_pos();
    if cal.pontos.len() < 2 && resp.clicked_by(egui::PointerButton::Primary) {
        match resp.interact_pointer_pos().and_then(|m| v.to_uv(m)) {
            Some(q) if img.contem(q) => cal.pontos.push(q),
            _ => aviso = Some("Clique sobre a imagem, num ponto da medida que você conhece"),
        }
    }
    let marcas: Vec<Pos2> = cal.pontos.iter().map(|p| v.to_screen(*p)).collect();
    let linha: Vec<Pos2> = marcas.iter().copied().chain(mouse.filter(|_| marcas.len() == 1)).collect();
    if let [a, b] = linha[..] {
        painter.line_segment([a, b], Stroke::new(1.6, cor));
    }
    for p in marcas.iter().copied().chain(mouse.filter(|_| marcas.len() < 2)) {
        for d in [egui::vec2(9., 0.), egui::vec2(0., 9.)] {
            painter.line_segment([p - d, p + d], Stroke::new(1.6, cor));
        }
    }
    let (mut calibrar, mut desiste) = (None, false);
    if let [a, b] = cal.pontos[..] {
        let meio = marcas[0].lerp(marcas[1], 0.5);
        egui::Area::new(egui::Id::unique("sk_imagem_medida")).fixed_pos(meio + egui::vec2(-60., 12.)).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(RichText::new(tr("Distância real entre os dois pontos, em mm (aceita expressão)")).small());
                ui.add(egui::TextEdit::singleline(&mut cal.texto).desired_width(120.)).request_focus();
                let valor = fenkra_core::expr::eval_str(&cal.texto, vars);
                if valor.is_err() && !cal.texto.trim().is_empty() {
                    ui.label(RichText::new(tr("expressão inválida")).small().color(crate::theme::st_err()));
                }
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                desiste = ui.input(|i| i.key_pressed(egui::Key::Escape));
                let ok = ui.add_enabled(valor.is_ok(), egui::Button::new(tr("Ajustar escala"))).clicked();
                if let (true, Ok(x)) = (enter || ok, valor) {
                    calibrar = Some((a, b, x));
                }
            });
        });
    } else if let Some(m) = mouse {
        let dica = if cal.pontos.is_empty() { "Clique no começo de uma medida que você conhece na imagem" } else { "Clique no fim da medida" };
        painter.text(m + egui::vec2(16., 16.), egui::Align2::LEFT_TOP, format!("{} · {}", tr(dica), tr("Esc cancela")), egui::FontId::proportional(crate::acessibilidade::fonte_3d(11.)), ui.visuals().strong_text_color());
    }
    if desiste {
        if let Some(e) = app.sketch.as_mut() {
            e.imagem.calibra = None;
        }
        return;
    }
    let sketch = img.sketch;
    if let (Some((a, b, real)), Some(i)) = (calibrar, app.open.doc.imagem_sketch_mut(sketch)) {
        match i.calibra(a, b, real) {
            Ok(()) => {
                i.travada = true;
                if let Some(e) = app.sketch.as_mut() {
                    e.imagem.calibra = None;
                }
                app.toast(tr("Escala ajustada. A imagem ficou travada para não sair do lugar").to_string(), false);
            }
            Err(m) => {
                // com os pontos juntos não há campo que resolva: a medida recomeça
                if m == fenkra_core::sketch_imagem::PONTOS_JUNTOS {
                    if let Some(e) = app.sketch.as_mut() {
                        e.imagem.calibra = Some(Calibra::default());
                    }
                }
                aviso = Some(m);
            }
        }
    }
    if let Some(m) = aviso {
        app.toast(crate::i18n::tr_msg(&m).to_string(), true);
    }
}

/// Põe a imagem no sketch: nova, no meio da origem; ou no lugar da que já estava, com a mesma largura.
pub fn insere(doc: &mut fenkra_core::Document, sketch: fenkra_core::Id, nome: String, (pixels, dados): ([u32; 2], ImagemEmbutida)) {
    let nova = match doc.imagem_sketch(sketch).cloned() {
        // outra proporção pode ser outro desenho: a escala precisa ser conferida
        Some(v) => ImagemSketch { nome, calibrada: v.calibrada && v.pixels == pixels, pixels, dados, visivel: true, ..v },
        None => ImagemSketch::nova(sketch, nome, pixels, LARGURA_INICIAL, [0., 0.], dados),
    };
    doc.set_imagem_sketch(nova);
}

fn escolhe(app: &mut App, sketch: fenkra_core::Id) {
    let Some(p) = crate::dialogo_dono::novo().add_filter(tr("Imagem"), &["png", "jpg", "jpeg"]).pick_file() else { return };
    match arquivo::le(&p) {
        Ok(x) => {
            let nome = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            insere(&mut app.open.doc, sketch, nome, x);
            app.toast(tr("Imagem guardada no projeto. Use Calibrar por medida para acertar a escala").to_string(), false);
        }
        Err(m) => app.toast(crate::i18n::tr_msg(&m).to_string(), true),
    }
}

/// Parte "Imagem de referência" do painel do sketch.
pub fn painel(app: &mut App, ui: &mut egui::Ui) {
    let Some(edit) = app.sketch.as_mut() else { return };
    let sketch = edit.feature;
    let (mut trocar, mut tirar, mut medir) = (false, false, None);
    let img = app.open.doc.imagem_sketch_mut(sketch);
    let aberto = img.is_some();
    egui::CollapsingHeader::new(tr("Imagem de referência")).id_salt("sk_imagem").default_open(aberto).show(ui, |ui| {
        let Some(i) = img else {
            trocar = ui.button(tr("Inserir imagem…")).on_hover_text(tr("Põe um PNG ou JPEG atrás do desenho, para traçar por cima. A imagem fica guardada dentro do projeto.")).clicked();
            return;
        };
        if !i.nome.is_empty() {
            ui.add(egui::Label::new(RichText::new(&i.nome).weak().small()).truncate());
        }
        if let Some((d, Err(m))) = &edit.imagem.textura {
            if d.mesma(&i.dados) {
                ui.label(RichText::new(format!("⚠ {}", crate::i18n::tr_msg(&m).to_string())).color(crate::theme::st_warn()));
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut i.visivel, tr("Mostrar imagem"));
            ui.checkbox(&mut i.travada, tr("Travar")).on_hover_text(tr("Travada, a imagem não anda nem muda de tamanho. Destravada, arraste o meio para mover e os cantos para escalar."));
        });
        ui.label(tr("Transparência"));
        let mut pct = i.transparencia * 100.;
        if ui.add(crate::ui_ext::slider(&mut pct, 0.0..=100.).suffix(" %").fixed_decimals(0)).on_hover_text(tr("0 % é opaca; 100 % some.")).changed() {
            i.transparencia = (pct / 100.).clamp(0., 1.);
        }
        ui.add_enabled_ui(!i.travada, |ui| {
            let mut largura = i.largura;
            if ui.add(dv(&mut largura).speed(1.).range(LARGURA).max_decimals(2).prefix(format!("{} ", tr("largura"))).suffix(" mm")).on_hover_text(tr("Largura da imagem no plano. A altura acompanha a proporção.")).changed() && largura > 0. {
                let meio = i.ponto(0.5, 0.5);
                if i.escala(meio, largura / i.largura).is_ok() {
                    i.calibrada = false;
                }
            }
            ui.add(dv(&mut i.giro).speed(0.5).range(-360.0..=360.).max_decimals(2).prefix(format!("{} ", tr("giro"))).suffix("°")).on_hover_text(tr("Gira a imagem em torno do canto inferior esquerdo."));
            ui.horizontal(|ui| {
                ui.add(dv(&mut i.pos[0]).speed(0.5).prefix("H ")).on_hover_text(tr("Canto inferior esquerdo da imagem."));
                ui.add(dv(&mut i.pos[1]).speed(0.5).prefix("V ")).on_hover_text(tr("Canto inferior esquerdo da imagem."));
            });
        });
        ui.label(RichText::new(tr(if i.calibrada { "Escala conferida por uma medida." } else { "Escala ainda não conferida." })).weak().small());
        if edit.imagem.calibra.is_some() {
            if ui.button(tr("Cancelar medida")).clicked() {
                medir = Some(false);
            }
        } else if ui.add_enabled(i.visivel, egui::Button::new(tr("Calibrar por medida"))).on_hover_text(tr("Clique em dois pontos da imagem cuja distância você conhece e digite o valor real: a imagem ajusta a escala.")).clicked() {
            medir = Some(true);
        }
        ui.horizontal_wrapped(|ui| {
            trocar = ui.button(tr("Trocar imagem…")).on_hover_text(tr("Põe outro arquivo no mesmo lugar.")).clicked();
            tirar = ui.button(tr("Remover imagem")).clicked();
        });
    });
    match medir {
        Some(true) => {
            edit.set_tool(Tool::Select);
            edit.imagem.calibra = Some(Calibra::default());
        }
        Some(false) => edit.imagem.calibra = None,
        None => {}
    }
    if tirar {
        app.open.doc.tira_imagem_sketch(sketch);
    }
    if trocar {
        escolhe(app, sketch);
    }
}

/// `FENKRA_DEMO_SKETCH=imagem` ou `imagem_medida`: a chapa de exemplo já no sketch.
pub fn demo(doc: &mut fenkra_core::Document, sketch: fenkra_core::Id) {
    if let Ok(x) = arquivo::prepara(&arquivo::exemplo()) {
        insere(doc, sketch, "chapa.png".into(), x);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arrasto(alca: usize) -> (Arrasto, P) {
        let (px, dados) = arquivo::prepara(&arquivo::exemplo()).unwrap();
        // 200 × 150 com o meio na origem: cantos em (±100, ±75)
        let i = ImagemSketch::nova(fenkra_core::Id(1), "a".into(), px, LARGURA_INICIAL, [0., 0.], dados);
        let de = alcas(&i)[alca];
        (Arrasto { alca, inicio: i, de }, de)
    }

    #[test]
    fn o_meio_move_e_o_canto_escala_em_torno_do_oposto() {
        let (a, _) = arrasto(4);
        let i = arrastada(&a, [30., -10.]);
        assert!((i.pos[0] + 70.).abs() < 1e-9 && (i.pos[1] + 85.).abs() < 1e-9 && i.largura == 200.);
        // canto superior direito de (100, 75) a (200, 150): a diagonal cresce de 250 para 375, 1,5 vez
        let (a, _) = arrasto(2);
        let i = arrastada(&a, [200., 150.]);
        assert!((i.largura - 300.).abs() < 1e-9 && (i.altura() - 225.).abs() < 1e-9);
        assert!((i.pos[0] + 100.).abs() < 1e-9 && (i.pos[1] + 75.).abs() < 1e-9, "o canto oposto fica: {:?}", i.pos);
        // passar do canto oposto não vira a imagem do avesso
        assert_eq!(arrastada(&a, [-900., -900.]), a.inicio);
    }

    #[test]
    fn trocar_o_arquivo_mantem_o_lugar_e_pede_nova_conferencia_se_a_proporcao_muda() {
        let (a, _) = arrasto(4);
        let mut d = fenkra_core::Document::new("x");
        let mut i = a.inicio.clone();
        (i.calibrada, i.travada, i.largura) = (true, true, 340.);
        d.set_imagem_sketch(i.clone());
        insere(&mut d, i.sketch, "b.png".into(), ([400, 300], i.dados.clone()));
        let b = d.imagem_sketch(i.sketch).unwrap();
        assert!(b.calibrada && b.travada && b.largura == 340. && b.nome == "b.png");
        insere(&mut d, i.sketch, "c.png".into(), ([100, 300], i.dados.clone()));
        assert!(!d.imagem_sketch(i.sketch).unwrap().calibrada);
    }
}
