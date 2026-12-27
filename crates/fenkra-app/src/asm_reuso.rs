// SPDX-License-Identifier: LGPL-2.1-or-later
//! Comando Reusar padrão (B497): o parafuso montado num furo vai para os outros furos do padrão, com as
//! mesmas restrições. O modelo mora em `fenkra_montagem::reuso`; aqui ficam a escolha das peças, o
//! painel, os fantasmas e as marcas dos furos. Também mora aqui o aviso da atualização sob pedido.

use crate::app::App;
use crate::asm_ui::AsmState;
use crate::i18n::tr;
use crate::paineis::{self, Encaixe, Painel};
use crate::picking::Pick;
use crate::render::Camera;
use eframe::egui::{self, Rect, RichText, Sense, Stroke};
use fenkra_core::Id;
use fenkra_montagem::reuso::{self, Plano, Relatorio};
use fenkra_montagem::{view, NodeKind, Placement};
use glam::Vec3;

pub const PAINEL: &str = "reusar_padrao";
/// Botão Atualizar da linha de pendentes, na árvore (ver `asm_ui::node_action`).
pub const ACAO_ATUALIZAR: u8 = 47;

pub struct Estado {
    /// o parafuso e o que vai junto
    pub comps: Vec<Id>,
    pub plano: Option<Result<Plano, String>>,
    /// um por furo do plano: montar ou não
    pub usar: Vec<bool>,
}

impl Estado {
    pub fn escolhidos(&self) -> Vec<usize> {
        self.usar.iter().enumerate().filter(|(_, u)| **u).map(|(i, _)| i).collect()
    }

    fn plano_bom(&self) -> Option<&Plano> {
        self.plano.as_ref().and_then(|p| p.as_ref().ok())
    }
}

fn componente(st: &AsmState, id: Id) -> bool {
    st.asm.node(id).is_some_and(|n| !matches!(n.kind, NodeKind::Group))
}

pub fn abrir(st: &mut AsmState) {
    let mut comps: Vec<Id> = st.sel.into_iter().chain(st.multi.iter().copied()).filter(|c| componente(st, *c)).collect();
    comps.sort();
    comps.dedup();
    let mut e = Estado { comps, plano: None, usar: vec![] };
    planejar(st, &mut e);
    st.reuso = Some(e);
    st.fantasma_novo = true;
}

pub fn cancelar(st: &mut AsmState) {
    st.reuso = None;
    st.fantasma_novo = true;
}

/// Acha o padrão para as peças escolhidas. Lê a peça dos furos, então só roda quando a escolha muda.
fn planejar(st: &mut AsmState, e: &mut Estado) {
    let dir = st.dir();
    e.plano = (!e.comps.is_empty()).then(|| reuso::planejar(&st.asm, dir.as_deref(), &mut st.cache, &e.comps));
    e.usar = e.plano_bom().map(|p| p.lugares.iter().map(|l| !l.ocupado).collect()).unwrap_or_default();
    st.fantasma_novo = true;
}

/// Monta nos furos marcados, com um desfazer.
pub fn aceitar(st: &mut AsmState) -> Result<Relatorio, String> {
    let Some(e) = st.reuso.as_ref() else { return Err("nenhum padrão aberto".into()) };
    let plano = match &e.plano {
        Some(Ok(p)) => p.clone(),
        Some(Err(m)) => return Err(m.clone()),
        None => return Err("escolha o parafuso já montado num dos furos".into()),
    };
    let (comps, escolhidos) = (e.comps.clone(), e.escolhidos());
    if escolhidos.is_empty() {
        return Err("marque pelo menos um furo".into());
    }
    let dir = st.dir();
    st.push_undo();
    let rel = reuso::montar(&mut st.asm, dir.as_deref(), &mut st.cache, &comps, &plano, &escolhidos);
    st.reuso = None;
    st.solve();
    st.fantasma_novo = true;
    Ok(rel)
}

fn concluir(app: &mut App) {
    let Some(st) = app.asm.as_mut() else { return };
    match aceitar(st) {
        Ok(r) if r.nao_herdadas.is_empty() => app.toast(format!("{} {} · {} {}", r.criados.len(), tr("componentes montados"), r.restricoes, tr("restrições herdadas")), false),
        Ok(r) => app.toast(format!("{} {}. {} {}", r.criados.len(), tr("componentes montados"), tr("Sem face correspondente em algum furo, ficou de fora:"), r.nao_herdadas.join(", ")), true),
        Err(m) => app.toast(crate::i18n::tr_msg(&m).to_string(), true),
    }
}

pub fn apos_viewport(app: &mut App) -> bool {
    if !app.asm.as_ref().is_some_and(|s| s.reuso.is_some()) {
        return false;
    }
    let picks = std::mem::take(&mut app.picks);
    let st = app.asm.as_mut().expect("montagem aberta");
    let Some(mut e) = st.reuso.take() else { return true };
    for p in picks {
        let (Pick::Face { body, .. } | Pick::Edge { body, .. } | Pick::Vertex { body, .. }) = p else { continue };
        let Some(c) = st.comp_de(body).filter(|c| componente(st, *c)) else { continue };
        // clicar de novo tira: é assim que a arruela entra e sai do grupo
        match e.comps.iter().position(|x| *x == c) {
            Some(i) => {
                e.comps.remove(i);
            }
            None => e.comps.push(c),
        }
        planejar(st, &mut e);
    }
    st.reuso = Some(e);
    true
}

pub fn teclas(app: &mut App, ctx: &egui::Context) {
    if !app.asm.as_ref().is_some_and(|s| s.reuso.is_some()) || ctx.egui_wants_keyboard_input() {
        return;
    }
    let (enter, esc) = ctx.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, egui::Key::Enter), i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)));
    if esc {
        cancelar(app.asm.as_mut().expect("montagem aberta"));
    } else if enter {
        concluir(app);
    }
}

fn conteudo(ui: &mut egui::Ui, st: &AsmState, e: &mut Estado) -> bool {
    let mut mudou = false;
    crate::editor::section(ui, "Peças");
    if e.comps.is_empty() {
        ui.label(tr("Clique no parafuso já montado num dos furos. Arruela e porca podem ir junto."));
        return false;
    }
    for c in &e.comps {
        ui.label(format!("• {}", st.asm.name_of(*c)));
    }
    ui.label(RichText::new(tr("Clicar numa peça a põe ou tira do grupo.")).small().weak());
    crate::editor::section(ui, "Furos do padrão");
    match e.plano.as_ref() {
        Some(Err(m)) => {
            ui.add(egui::Label::new(RichText::new(crate::i18n::tr_msg(&m).to_string()).color(crate::theme::st_err())).wrap());
        }
        Some(Ok(p)) => {
            ui.label(format!("{} · {}", p.padrao, st.asm.name_of(p.base)));
            for (i, l) in p.lugares.iter().enumerate() {
                let Some(u) = e.usar.get_mut(i) else { continue };
                let nome = format!("{} {}{}", tr("Furo"), i + 2, if l.ocupado { format!(" · {}", tr("já tem esta peça")) } else { String::new() });
                mudou |= ui.add_enabled(!l.ocupado, egui::Checkbox::new(u, nome)).changed();
            }
            if p.lugares.iter().all(|l| l.ocupado) {
                ui.label(RichText::new(tr("Todos os furos do padrão já têm esta peça.")).small().weak());
            }
        }
        None => {}
    }
    ui.label(RichText::new(tr("Enter aceita, Esc cancela.")).small().weak());
    mudou
}

pub fn painel(app: &mut App, ctx: &egui::Context, area: Rect) {
    if app.settings.bench != crate::settings::Bench::Montagem {
        return;
    }
    let Some(st) = app.asm.as_mut() else { return };
    let Some(mut e) = st.reuso.take() else { return };
    let cfg = Painel { nome: PAINEL.into(), titulo: tr("Reusar padrão de furos").to_string(), padrao: paineis::ao_lado_da_arvore(area), largura: 300., redimensiona: false };
    let posicao = app.settings.painel(PAINEL, Encaixe::Esquerda);
    let (mut ok, mut nao, mut mudou) = (false, false, false);
    let motivo = e.escolhidos().is_empty().then_some("Falta escolher ao menos um furo.");
    let saida = paineis::mostrar(ctx, area, &cfg, posicao, |ui| {
        ui.horizontal(|ui| {
            ok = crate::barra_comando::concluir(ui, motivo.map(tr), tr("Enter"));
            nao = crate::barra_comando::discreto(ui, tr("✖ Cancelar").to_string(), 88.).clicked();
        });
        ui.separator();
        mudou = conteudo(ui, st, &mut e);
    });
    if let Some(p) = saida.movido {
        app.settings.guardar_painel(PAINEL, p);
    }
    st.reuso = Some(e);
    if mudou {
        st.fantasma_novo = true;
    }
    if nao {
        cancelar(st);
    } else if ok {
        concluir(app);
    }
}

/// Fantasmas das cópias nos furos marcados.
pub fn na_cena(st: Option<&AsmState>, v: &egui::Visuals, cena: &mut crate::render::Scene) {
    let Some(st) = st else { return };
    let (Some(e), Some(vista)) = (st.reuso.as_ref(), st.view.as_ref()) else { return };
    let Some(p) = e.plano_bom() else { return };
    let c = crate::theme::accent(v);
    for l in e.escolhidos().into_iter().filter_map(|i| p.lugares.get(i)) {
        let anda = Placement { origin: l.anda, ..Default::default() };
        for b in vista.bodies.iter().filter(|b| e.comps.contains(&b.collector)) {
            let m = view::transformed(&b.mesh, &anda);
            for fi in 0..m.face_ranges.len() {
                crate::previa::face_fantasma(&mut cena.ghost, &m, fi, [c.r(), c.g(), c.b()]);
            }
        }
    }
}

/// Marca clicável em cada furo livre: cheia monta, vazada pula.
pub fn overlay(app: &mut App, ui: &mut egui::Ui, rect: Rect, cam: &Camera) {
    if app.settings.bench != crate::settings::Bench::Montagem {
        return;
    }
    let Some(st) = app.asm.as_mut() else { return };
    let Some(e) = st.reuso.as_mut() else { return };
    let Some(Ok(p)) = &e.plano else { return };
    let cor = crate::theme::accent(ui.visuals());
    let mut mudou = false;
    for (i, l) in p.lugares.iter().enumerate().filter(|(_, l)| !l.ocupado) {
        let Some(at) = cam.project(rect, Vec3::from_array(l.centro.map(|v| v as f32))).filter(|q| rect.contains(*q)) else { continue };
        let Some(u) = e.usar.get_mut(i) else { continue };
        let r = ui.interact(Rect::from_center_size(at, egui::vec2(18., 18.)), egui::Id::new(("reuso_furo", i)), Sense::click()).on_hover_text(tr("Clique para montar ou pular este furo"));
        let painter = ui.painter_at(rect);
        let raio = if r.hovered() { 7. } else { 5.5 };
        if *u {
            painter.circle_filled(at, raio, cor);
        } else {
            painter.circle_stroke(at, raio, Stroke::new(1.6, cor));
        }
        if r.clicked() {
            *u = !*u;
            mudou = true;
        }
    }
    if mudou {
        st.fantasma_novo = true;
    }
}

/// Linha no topo das restrições, com a atualização sob pedido ligada: quantas esperam e o botão.
pub fn aviso_sob_pedido(ui: &mut egui::Ui, pendentes: usize, act: &mut Option<(Id, u8)>) {
    ui.horizontal_wrapped(|ui| {
        let t = if pendentes == 0 { tr("Sob pedido: nada pendente").to_string() } else { format!("{pendentes} {}", tr("esperando o Atualizar")) };
        ui.label(RichText::new(t).small().weak()).on_hover_text(tr("Atualização sob pedido ligada: restrição nova ou mudada só move as peças quando você pedir."));
        if pendentes > 0 && ui.small_button(tr("Atualizar")).on_hover_text(tr("Resolve as restrições pendentes agora.")).clicked() {
            *act = Some((fenkra_montagem::ORIGEM, ACAO_ATUALIZAR));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use fenkra_montagem::reuso::Lugar;
    use fenkra_montagem::{Assembly, Geom, MateKind, MateRef};

    fn duas() -> (AsmState, Id, Id) {
        let mut a = Assembly::new("t");
        let f = a.add_component("Base", NodeKind::Part { path: "b.fkp".into() }, Placement::default(), None);
        let m = a.add_component("Pino", NodeKind::Part { path: "p.fkp".into() }, Placement { origin: [0., 0., 30.], ..Default::default() }, None);
        (AsmState::new(a, None), f, m)
    }

    fn plano(comp: Id, z: f64) -> MateRef {
        MateRef { comp, geom: Geom::Plane { p: [0.; 3], n: [0., 0., z] }, pick: None, viva: None }
    }

    /// Contato entre z = 0 da base e o fundo do pino, que está em z = 30: com o modo ligado o pino fica
    /// em 30 e a restrição aparece pendente; o Atualizar leva a 0.
    #[test]
    fn sob_pedido_nada_se_move_antes_do_atualizar() {
        let (mut st, f, m) = duas();
        st.asm.sob_pedido = true;
        let id = st.asm.add_mate(MateKind::Contact, plano(f, 1.), plano(m, -1.));
        st.solve();
        assert_eq!(st.asm.node(m).unwrap().placement.origin, [0., 0., 30.]);
        assert_eq!(st.pendentes, vec![id]);
        // salvar e abrir continua no mesmo modo
        assert!(Assembly::from_json(&st.asm.to_json()).unwrap().sob_pedido);
        st.atualizar_agora();
        assert!(st.asm.node(m).unwrap().placement.origin[2].abs() < 1e-6);
        assert!(st.pendentes.is_empty() && st.asm.sob_pedido, "o modo continua ligado");
        // desligado, mover à mão volta ao lugar na hora
        st.asm.sob_pedido = false;
        st.asm.node_mut(m).unwrap().placement.origin = [0., 0., 12.];
        st.solve();
        assert!(st.asm.node(m).unwrap().placement.origin[2].abs() < 1e-6);
    }

    #[test]
    fn aceitar_sem_plano_explica_e_nao_mexe() {
        let (mut st, _, m) = duas();
        st.sel = Some(m);
        abrir(&mut st);
        assert!(aceitar(&mut st).unwrap_err().contains("coincidência"));
        assert!(st.undo.is_empty() && st.asm.nodes.len() == 2);
        cancelar(&mut st);
        assert!(st.reuso.is_none());
    }

    #[test]
    fn furo_desmarcado_fica_de_fora_e_o_painel_desenha() {
        let (mut st, f, m) = duas();
        let l = |x: f64, ocupado: bool| Lugar { anda: [x, 0., 0.], centro: [x, 0., 0.], ocupado };
        let p = Plano { base: f, padrao: "Furo 1".into(), lugares: vec![l(20., false), l(40., true), l(60., false)] };
        let mut e = Estado { comps: vec![m], plano: Some(Ok(p)), usar: vec![true, false, false] };
        let ctx = egui::Context::default();
        let mut saida = ctx.run_ui(egui::RawInput::default(), |ui| {
            conteudo(ui, &st, &mut e);
        });
        saida.textures_delta.clear();
        assert_eq!(e.escolhidos(), vec![0]);
        st.reuso = Some(e);
        let r = aceitar(&mut st).unwrap();
        assert_eq!((r.criados.len(), st.undo.len()), (1, 1));
        assert_eq!(st.asm.node(r.criados[0]).unwrap().placement.origin, [20., 0., 30.]);
    }
}
