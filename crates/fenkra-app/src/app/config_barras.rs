// SPDX-License-Identifier: LGPL-2.1-or-later
//! B626: a página "Área de trabalho": um mapa da janela em miniatura, com cada barra onde ela está
//! agora (arraste para outra borda), e a lista com liga/desliga e lugar, para quem não quer arrastar.
//! Usa o mesmo layout por bancada das barras de verdade (B502, ADR 0104).

use crate::ajuste_ui as ui_a;
use crate::barras_layout::Barra;
use crate::i18n::tr;
use crate::personaliza::sem_acento;
use crate::settings::{Dock, Group, Settings};
use eframe::egui::{self, pos2, vec2, Rect, Sense, Stroke, Ui};

#[derive(Default)]
pub struct EstadoBarras {
    pub busca: String,
    /// lista todas as barras do programa, e não só as da bancada atual
    pub todas: bool,
    pub marcada: Option<Barra>,
    /// a marcada foi escolhida no mapa: rolar a lista até ela uma vez
    rolar: bool,
}

/// Lugares escolhíveis para uma barra visível (ocultar é a chave ao lado).
const LUGARES: [(Dock, &str); 5] = [(Dock::Topo, "Topo"), (Dock::Lateral, "Esquerda"), (Dock::Direita, "Direita"), (Dock::Baixo, "Embaixo"), (Dock::Flutuante, "Flutuante")];

fn nome_do_lugar(d: Dock) -> &'static str {
    tr(LUGARES.iter().find(|l| l.0 == d).map_or("Oculta", |l| l.1))
}

/// Todas as barras do programa: os grupos e as caixas da pessoa.
fn todas(s: &Settings) -> Vec<Barra> {
    Group::ALL.into_iter().map(Barra::Grupo).chain((0..s.custom.groups.len()).map(Barra::Minha)).collect()
}

/// Nomes, para a busca das configurações achar uma barra.
pub fn nomes(s: &Settings) -> Vec<String> {
    todas(s).into_iter().map(|b| s.nome_da_barra(b)).collect()
}

/// As barras que a lista mostra, com o filtro. `global` é a busca da janela inteira.
pub fn listadas(s: &Settings, sketching: bool, e: &EstadoBarras, global: &str) -> Vec<Barra> {
    let base = if e.todas || !global.is_empty() { todas(s) } else { s.barras_da_bancada(sketching) };
    let local = sem_acento(&e.busca);
    // a busca geral só filtra quando é por nome de barra
    let global = if base.iter().any(|b| sem_acento(&s.nome_da_barra(*b)).contains(global)) { global } else { "" };
    base.into_iter()
        .filter(|b| {
            let n = sem_acento(&s.nome_da_barra(*b));
            n.contains(&local) && n.contains(global)
        })
        .collect()
}

/// Desenha o editor. Devolve `true` quando a pessoa pediu para desfazer.
pub fn editor(ui: &mut Ui, ajuda: &str, s: &mut Settings, sketching: bool, pode_desfazer: bool, e: &mut EstadoBarras, global: &str) -> bool {
    let mut desfazer = false;
    ui_a::bloco(ui, "", "", |ui| {
        ui_a::nota(ui, ajuda);
        ui.horizontal_wrapped(|ui| {
            desfazer = ui.add_enabled_ui(pode_desfazer, |ui| ui_a::botao(ui, tr("Desfazer"), false)).inner.clicked();
            if ui_a::botao(ui, tr("Restaurar o layout desta bancada"), false).on_hover_text(tr("Volta painéis e barras desta bancada ao lugar padrão")).clicked() {
                s.restaurar_paineis();
                s.restaurar_barras();
                crate::barras_layout::esquecer_tamanhos(ui.ctx());
            }
        });
        ui.add_space(8.);
        mapa(ui, s, sketching, e);
        ui.add_space(12.);
        ui.horizontal(|ui| {
            let largura = (ui.available_width() - 250.).clamp(150., 260.);
            ui_a::busca(ui, egui::Id::unique("config_busca_barra"), &mut e.busca, tr("Buscar barra…"), largura);
            ui_a::segmentado(ui, &mut e.todas, &[(false, tr("Desta bancada")), (true, tr("Todas"))], 220.);
        });
        let lista = listadas(s, sketching, e, global);
        ui.horizontal_wrapped(|ui| {
            if ui_a::botao(ui, tr("Mostrar as listadas"), false).clicked() {
                lista.iter().for_each(|b| s.abrir_barra(*b, true));
            }
            if ui_a::botao(ui, tr("Ocultar as listadas"), false).clicked() {
                lista.iter().for_each(|b| s.abrir_barra(*b, false));
            }
            let mut destino = None;
            egui::ComboBox::from_id_salt("config_mover_barras").selected_text(tr("Mover as listadas para…")).width(190.).show_ui(ui, |ui| {
                for (d, n) in LUGARES {
                    if ui.selectable_label(false, tr(n)).clicked() {
                        destino = Some(d);
                    }
                }
            });
            if let Some(d) = destino {
                lista.iter().for_each(|b| s.mover_barra(*b, d));
            }
        });
        tabela(ui, s, &lista, e);
    });
    desfazer
}

/// Colunas fixas: nome, visível e lugar.
fn colunas(r: Rect) -> (Rect, Rect, Rect) {
    let lugar = Rect::from_min_max(pos2(r.right() - 140., r.top()), r.max);
    let visivel = Rect::from_min_max(pos2(lugar.left() - 62., r.top()), pos2(lugar.left() - 8., r.bottom()));
    (Rect::from_min_max(r.min, pos2(visivel.left() - 8., r.bottom())), visivel, lugar)
}

fn tabela(ui: &mut Ui, s: &mut Settings, lista: &[Barra], e: &mut EstadoBarras) {
    let c = ui_a::cores(ui);
    let (cab, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.), Sense::hover());
    let (n, v, l) = colunas(cab);
    for (r, t) in [(n, "Barra"), (v, "Visível"), (l, "Posição")] {
        ui.painter().text(pos2(r.left() + 4., r.center().y), egui::Align2::LEFT_CENTER, tr(t), egui::FontId::proportional(11.5), c.fraco);
    }
    ui_a::fio(ui);
    if lista.is_empty() {
        ui_a::nota(ui, tr("Nenhuma barra com esse nome."));
    }
    for b in lista {
        let nome = s.nome_da_barra(*b);
        let id = egui::Id::unique(("config_barra", nome.as_str()));
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::hover());
        let (rn, rv, rl) = colunas(r);
        let resp = ui.interact(rn, id, Sense::click_and_drag());
        let marcada = e.marcada == Some(*b);
        if marcada {
            ui.painter().rect_filled(r, c.raio(), c.veu);
            ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(0., 5.), vec2(3., r.height() - 10.)), 0., c.destaque);
            if e.rolar {
                resp.scroll_to_me(Some(egui::Align::Center));
                e.rolar = false;
            }
        } else if resp.hovered() {
            ui.painter().rect_filled(r, c.raio(), c.controle);
        }
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, marcada, nome.as_str()));
        let mut job = egui::text::LayoutJob::simple_singleline(ui_a::esboco(&nome).into_owned(), egui::FontId::proportional(13.), c.texto);
        job.wrap = egui::text::TextWrapping::truncate_at_width(rn.width() - 14.);
        let g = ui.painter().layout_job(job);
        let cortado = g.elided;
        ui.painter().galley(pos2(rn.left() + 10., rn.center().y - g.size().y / 2.), g, c.texto);
        if resp.clicked() {
            e.marcada = Some(*b);
        }
        if resp.drag_started() {
            e.marcada = Some(*b);
            egui::DragAndDrop::set_payload(ui.ctx(), *b);
        }
        ui_a::dica_se_cortado(resp, cortado, &nome).on_hover_cursor(egui::CursorIcon::Grab);

        let mut visivel = s.doca_da_barra(*b) != Dock::Oculta;
        let antes = visivel;
        ui.scope_builder(egui::UiBuilder::new().id_salt((id, "visivel")).max_rect(rv).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
            ui_a::chave(ui, &mut visivel, &format!("{}: {nome}", tr("Visível")));
        });
        if visivel != antes {
            s.abrir_barra(*b, visivel);
        }
        let atual = s.lugar_da_barra(*b).borda;
        let mut novo = atual;
        ui.scope_builder(egui::UiBuilder::new().id_salt((id, "lugar")).max_rect(rl).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
            ui.spacing_mut().interact_size.y = 26.;
            egui::ComboBox::from_id_salt((id, "combo")).selected_text(nome_do_lugar(atual)).width(rl.width() - 14.).show_ui(ui, |ui| {
                for (d, n) in LUGARES {
                    ui.selectable_value(&mut novo, d, tr(n));
                }
            });
        });
        if novo != atual {
            s.mover_barra(*b, novo);
        }
    }
}

/// Zonas do mapa, na mesma disposição da janela.
struct Zonas {
    topo: Rect,
    baixo: Rect,
    esquerda: Rect,
    arvore: Rect,
    direita: Rect,
    vista: Rect,
}

fn zonas(r: Rect) -> Zonas {
    let r = r.shrink(4.);
    let menu = 12.;
    let faixa = 34.;
    let topo = Rect::from_min_size(pos2(r.left(), r.top() + menu + 3.), vec2(r.width(), faixa));
    let baixo = Rect::from_min_max(pos2(r.left(), r.bottom() - faixa), r.max);
    let meio = Rect::from_min_max(pos2(r.left(), topo.bottom() + 3.), pos2(r.right(), baixo.top() - 3.));
    let esquerda = Rect::from_min_size(meio.min, vec2(meio.width() * 0.19, meio.height()));
    let arvore = Rect::from_min_size(pos2(esquerda.right() + 3., meio.top()), vec2(meio.width() * 0.13, meio.height()));
    let direita = Rect::from_min_max(pos2(meio.right() - meio.width() * 0.23, meio.top()), meio.max);
    let vista = Rect::from_min_max(pos2(arvore.right() + 3., meio.top()), pos2(direita.left() - 3., meio.bottom()));
    Zonas { topo, baixo, esquerda, arvore, direita, vista }
}

fn zona_de(z: &Zonas, d: Dock) -> Rect {
    match d {
        Dock::Topo => z.topo,
        Dock::Baixo => z.baixo,
        Dock::Lateral => z.esquerda,
        Dock::Direita => z.direita,
        _ => z.vista,
    }
}

/// Uma barra no mapa: clica para marcar, arrasta para mudar de lugar.
fn ficha(ui: &mut Ui, r: Rect, nome: &str, barra: Option<Barra>, e: &mut EstadoBarras, id: egui::Id) {
    let c = ui_a::cores(ui);
    let resp = ui.interact(r, id, Sense::click_and_drag());
    let marcada = barra.is_some() && e.marcada == barra;
    let fundo = if marcada { c.destaque } else if resp.hovered() { c.veu } else { c.controle };
    let cor = if marcada { c.sobre_destaque } else { c.texto };
    let borda = if marcada { Stroke::new(1.5, c.destaque) } else if c.alto_contraste { Stroke::new(1., c.borda) } else { c.traco() };
    ui.painter().rect(r, c.raio(), fundo, borda, egui::StrokeKind::Inside);
    let mut job = egui::text::LayoutJob::simple_singleline(ui_a::esboco(nome).into_owned(), egui::FontId::proportional(12.), cor);
    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 6.);
    let g = ui.painter().layout_job(job);
    let cortado = g.elided;
    ui.painter().galley(r.center() - g.size() / 2., g, cor);
    if let Some(b) = barra {
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, marcada, nome));
        crate::teclado::anel_de_foco(ui, &resp, r);
        if resp.clicked() || resp.drag_started() {
            e.marcada = Some(b);
            e.rolar = resp.clicked();
        }
        if resp.drag_started() {
            egui::DragAndDrop::set_payload(ui.ctx(), b);
        }
        ui_a::dica_se_cortado(resp, cortado, nome).on_hover_cursor(egui::CursorIcon::Grab);
    } else {
        let _ = ui_a::dica_se_cortado(resp, cortado, nome);
    }
}

/// Fichas empilhadas (bordas em pé) ou em fileira (topo e base); o que não cabe vira "Mais N barras".
fn fichas(ui: &mut Ui, area: Rect, deitadas: bool, barras: &[Barra], s: &Settings, e: &mut EstadoBarras) {
    const ALTA: f32 = 24.;
    let area = area.shrink(3.);
    let n = barras.len();
    if n == 0 {
        return;
    }
    let cabem = if deitadas { (((area.width() + 3.) / 99.).floor() as usize).max(1) } else { (((area.height() + 3.) / (ALTA + 3.)).floor() as usize).max(1) };
    let mostra = if n > cabem { cabem - 1 } else { n };
    let largura = if deitadas { ((area.width() + 3.) / mostra.max(1).max(n.min(cabem)) as f32 - 3.).min(120.) } else { area.width() };
    let lugar = |k: usize| {
        if deitadas {
            Rect::from_min_size(pos2(area.left() + k as f32 * (largura + 3.), area.center().y - ALTA / 2.), vec2(largura, ALTA))
        } else {
            Rect::from_min_size(pos2(area.left(), area.top() + k as f32 * (ALTA + 3.)), vec2(largura, ALTA))
        }
    };
    for (k, b) in barras.iter().take(mostra).enumerate() {
        let nome = s.nome_da_barra(*b);
        ficha(ui, lugar(k), &nome, Some(*b), e, egui::Id::unique(("mapa_barra", nome.as_str())));
    }
    if mostra < n {
        let resto: Vec<String> = barras[mostra..].iter().map(|b| s.nome_da_barra(*b)).collect();
        let c = ui_a::cores(ui);
        let r = lugar(mostra);
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, tr("Mais {n} barras").replace("{n}", &(n - mostra).to_string()), egui::FontId::proportional(12.), c.fraco);
        ui.interact(r, egui::Id::unique(("mapa_resto", r.min.x as i32, r.min.y as i32)), Sense::hover()).on_hover_text(resto.join("\n"));
    }
}

fn mapa(ui: &mut Ui, s: &mut Settings, sketching: bool, e: &mut EstadoBarras) {
    let c = ui_a::cores(ui);
    let largura = ui.available_width();
    let alto = if largura < 480. { 240. } else { 300. };
    let (r, _) = ui.allocate_exact_size(vec2(largura, alto), Sense::hover());
    let z = zonas(r);
    ui.painter().rect(r, c.raio_cartao(), c.fundo, c.traco(), egui::StrokeKind::Inside);
    // menu e abas, só para situar
    let y = r.top() + 10.;
    ui.painter().rect_filled(Rect::from_min_size(pos2(r.left() + 8., y - 3.), vec2(14., 6.)), 0., c.fraco.gamma_multiply(0.6));
    for k in 0..6 {
        ui.painter().rect_filled(Rect::from_min_size(pos2(r.left() + 30. + k as f32 * 12., y - 3.), vec2(8., 6.)), 0., c.destaque.gamma_multiply(if k == 0 { 1. } else { 0.45 }));
    }
    // alto contraste: o quadro de fora basta; contorno em cada zona só durante o arraste
    let contorno = if c.alto_contraste { Stroke::NONE } else { c.traco() };
    for (area, rotulo) in [(z.arvore, "Árvore"), (z.vista, "Vista 3D")] {
        ui.painter().rect(area, c.raio(), c.cartao, contorno, egui::StrokeKind::Inside);
        let mut job = egui::text::LayoutJob::simple_singleline(tr(rotulo).to_string(), egui::FontId::proportional(12.), c.fraco);
        job.wrap = egui::text::TextWrapping::truncate_at_width(area.width() - 4.);
        let g = ui.painter().layout_job(job);
        ui.painter().galley(area.center() - g.size() / 2., g, c.fraco);
    }
    let visiveis = s.barras_da_bancada(sketching);
    for d in [Dock::Topo, Dock::Lateral, Dock::Direita, Dock::Baixo] {
        let area = zona_de(&z, d);
        ui.painter().rect_stroke(area, c.raio(), contorno, egui::StrokeKind::Inside);
        let aqui: Vec<Barra> = visiveis.iter().copied().filter(|b| s.doca_da_barra(*b) == d).collect();
        if aqui.is_empty() {
            ui.painter().text(area.center(), egui::Align2::CENTER_CENTER, nome_do_lugar(d), egui::FontId::proportional(12.), c.fraco);
        }
        fichas(ui, area, matches!(d, Dock::Topo | Dock::Baixo), &aqui, s, e);
    }
    // flutuantes sobre a vista, na proporção da posição delas na tela
    let tela = ui.ctx().content_rect();
    for (k, b) in visiveis.iter().filter(|b| s.doca_da_barra(**b) == Dock::Flutuante).enumerate() {
        let p = s.canto_da_barra(*b).map(|p| vec2((p.x / tela.width()).clamp(0., 1.), (p.y / tela.height()).clamp(0., 1.))).unwrap_or(vec2(0.1, 0.1 + 0.1 * k as f32));
        let tam = vec2(96., 24.);
        let canto = z.vista.min + vec2(p.x * (z.vista.width() - tam.x).max(0.), p.y * (z.vista.height() - tam.y).max(0.));
        let nome = s.nome_da_barra(*b);
        ficha(ui, Rect::from_min_size(canto, tam), &nome, Some(*b), e, egui::Id::unique(("mapa_barra", nome.as_str())));
    }
    let ocultas: Vec<Barra> = visiveis.iter().copied().filter(|b| s.doca_da_barra(*b) == Dock::Oculta).collect();
    let mut faixa_ocultas = Rect::NOTHING;
    if !ocultas.is_empty() || egui::DragAndDrop::has_payload_of_type::<Barra>(ui.ctx()) {
        let linha = ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(tr("Ocultas:")).size(12.).color(c.fraco));
            for b in &ocultas {
                let nome = s.nome_da_barra(*b);
                let l = ui.painter().layout_no_wrap(nome.clone(), egui::FontId::proportional(12.), c.texto).size().x;
                let (q, _) = ui.allocate_exact_size(vec2((l + 14.).min(170.), 24.), Sense::hover());
                ficha(ui, q, &nome, Some(*b), e, egui::Id::unique(("mapa_oculta", nome.as_str())));
            }
        });
        faixa_ocultas = linha.response.rect.expand2(vec2(0., 3.));
    }
    // arraste: destinos acesos, prévia sob o ponteiro e soltar
    let Some(b) = egui::DragAndDrop::payload::<Barra>(ui.ctx()) else { return };
    let b = *b;
    let Some(p) = ui.ctx().pointer_latest_pos() else { return };
    let alvo = [Dock::Topo, Dock::Baixo, Dock::Lateral, Dock::Direita, Dock::Flutuante].into_iter().find(|d| zona_de(&z, *d).contains(p)).or_else(|| faixa_ocultas.contains(p).then_some(Dock::Oculta));
    for d in [Dock::Topo, Dock::Baixo, Dock::Lateral, Dock::Direita] {
        ui.painter().rect_stroke(zona_de(&z, d), c.raio(), Stroke::new(1.5, c.destaque.gamma_multiply(0.55)), egui::StrokeKind::Inside);
    }
    if let Some(d) = alvo {
        let area = if d == Dock::Oculta { faixa_ocultas } else { zona_de(&z, d) };
        ui.painter().rect(area, c.raio(), c.destaque.gamma_multiply(0.16), Stroke::new(2., c.destaque), egui::StrokeKind::Inside);
    }
    let nome = s.nome_da_barra(b);
    let pintor = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("barra_no_ponteiro")));
    let destino = alvo.map_or(String::new(), |d| format!(" → {}", nome_do_lugar(d)));
    let g = pintor.layout_no_wrap(format!("{nome}{destino}"), egui::FontId::proportional(12.), c.texto);
    let q = Rect::from_min_size(p + vec2(14., 10.), g.size() + vec2(16., 10.));
    pintor.rect(q, c.raio(), c.cartao, Stroke::new(1.5, c.destaque), egui::StrokeKind::Inside);
    pintor.galley(q.min + vec2(8., 5.), g, c.texto);
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    ui.ctx().request_repaint();
    if ui.input(|i| i.pointer.any_released()) {
        match alvo {
            Some(Dock::Flutuante) => {
                let rel = (p - z.vista.min) / z.vista.size();
                s.soltar_barra(b, None, tela.min + rel * tela.size() * 0.8);
            }
            Some(d) => s.mover_barra(b, d),
            None => {}
        }
        egui::DragAndDrop::clear_payload(ui.ctx());
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn lista_so_a_bancada_por_padrao_e_a_busca_acha_as_outras() {
        let s = Settings::default();
        let mut e = EstadoBarras::default();
        let da_bancada = listadas(&s, false, &e, "");
        assert_eq!(da_bancada, s.barras_da_bancada(false));
        assert!(da_bancada.len() < Group::ALL.len());
        e.todas = true;
        assert_eq!(listadas(&s, false, &e, "").len(), Group::ALL.len() + s.custom.groups.len());
        e.busca = "membros".into();
        assert_eq!(listadas(&s, false, &e, ""), vec![Barra::Grupo(Group::Estrutural)]);
    }

    /// As zonas do mapa não se sobrepõem e ficam dentro dele.
    #[test]
    fn zonas_do_mapa_nao_se_sobrepoem() {
        for largura in [360., 640., 900.] {
            let r = Rect::from_min_size(pos2(0., 0.), vec2(largura, 240.));
            let z = zonas(r);
            let todas = [z.topo, z.baixo, z.esquerda, z.arvore, z.direita, z.vista];
            for (k, a) in todas.iter().enumerate() {
                assert!(r.contains_rect(*a) && a.width() > 20. && a.height() > 20., "{a:?}");
                for b in &todas[k + 1..] {
                    assert!(!a.shrink(0.5).intersects(b.shrink(0.5)), "{a:?} {b:?}");
                }
            }
        }
    }
}
