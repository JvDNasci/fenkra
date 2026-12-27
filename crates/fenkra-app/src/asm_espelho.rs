// SPDX-License-Identifier: LGPL-2.1-or-later
//! Comando Espelhar componente (B615). O modelo mora em `fenkra_montagem::espelho`; aqui ficam os dois
//! cliques (a peça e o espelho), o painel, o fantasma da cópia e o desenho do plano.
//!
//! O comando olha a peça e já propõe o caminho certo: com plano de simetria, a cópia usa o mesmo
//! arquivo; sem ele, nasce a peça oposta, ligada à original. Nenhum arquivo é gravado antes de aceitar.

use crate::app::App;
use crate::asm_ui::AsmState;
use crate::i18n::tr;
use crate::paineis::{self, Encaixe, Painel};
use crate::picking::Pick;
use crate::render::Camera;
use eframe::egui::{self, Color32, Rect, RichText, Stroke};
use fenkra_core::{Id, OriginPlane, PlaneRef};
use fenkra_montagem::espelho::{self, Espelhado, Sugestao};
use fenkra_montagem::load::full_path;
use fenkra_montagem::{view, Geom, MateRef, NodeKind, Placement, V3};
use glam::Vec3;

pub const PAINEL: &str = "espelho_componente";
/// Ações da linha do espelho na árvore (ver `asm_ui::node_action`).
pub const ACAO_EDITAR: u8 = 45;
pub const ACAO_APAGAR: u8 = 46;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Alvo {
    Peca,
    Plano,
}

/// O que a cópia usa, na escolha da pessoa.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Modo {
    /// o que a simetria da peça pedir
    #[default]
    Automatico,
    MesmoArquivo,
    PecaOposta,
}

pub struct Estado {
    pub fonte: Option<Id>,
    pub plano: Option<MateRef>,
    pub modo: Modo,
    pub alvo: Alvo,
    /// espelho em edição
    pub editando: Option<Id>,
    /// leitura da peça, com a peça e o plano para que ela vale
    leitura: Option<(Id, V3, Result<Sugestao, String>)>,
}

impl Estado {
    fn novo(fonte: Option<Id>) -> Self {
        Estado { fonte, plano: None, modo: Modo::Automatico, alvo: if fonte.is_some() { Alvo::Plano } else { Alvo::Peca }, editando: None, leitura: None }
    }

    fn sugestao(&self) -> Option<Sugestao> {
        self.leitura.as_ref().and_then(|l| l.2.as_ref().ok().copied())
    }

    pub fn oposta(&self) -> bool {
        match self.modo {
            Modo::Automatico => self.sugestao().is_some_and(|s| !s.simetrica),
            Modo::MesmoArquivo => false,
            Modo::PecaOposta => true,
        }
    }

    pub fn pronto(&self) -> bool {
        self.fonte.is_some() && self.plano.is_some() && self.sugestao().is_some()
    }

    fn erro(&self) -> Option<&str> {
        self.leitura.as_ref().and_then(|l| l.2.as_ref().err()).map(String::as_str)
    }
}

pub fn abrir(st: &mut AsmState) {
    let fonte = st.sel.filter(|s| st.asm.node(*s).is_some_and(|n| matches!(n.kind, NodeKind::Part { .. })));
    st.espelho = Some(Estado::novo(fonte));
    st.fantasma_novo = true;
}

pub fn editar(st: &mut AsmState, id: Id) {
    let Some(x) = st.asm.espelhados.iter().find(|e| e.id == id).cloned() else { return };
    let mut e = Estado::novo(Some(x.fonte));
    e.plano = Some(x.plano);
    e.modo = if x.oposta { Modo::PecaOposta } else { Modo::MesmoArquivo };
    e.editando = Some(id);
    ler(st, &mut e);
    st.espelho = Some(e);
    st.fantasma_novo = true;
}

pub fn cancelar(st: &mut AsmState) {
    st.espelho = None;
    st.fantasma_novo = true;
}

/// Lê a simetria da peça quando ela ou a direção do espelho muda: é uma conta com sólidos, cara
/// demais para cada quadro.
fn ler(st: &mut AsmState, e: &mut Estado) {
    let (Some(fonte), Some(r)) = (e.fonte, e.plano.as_ref()) else { return };
    let Some((_, n)) = st.asm.plano_do_espelho(r) else {
        e.leitura = Some((fonte, [0.; 3], Err("escolha uma face plana ou um plano para servir de espelho".into())));
        return;
    };
    if e.leitura.as_ref().is_some_and(|l| l.0 == fonte && l.1 == n) {
        return;
    }
    let dir = st.dir();
    let s = espelho::sugerir(&st.asm, dir.as_deref(), &mut st.cache, fonte, n);
    e.leitura = Some((fonte, n, s));
}

/// Posição do fantasma e se ele sai da malha refletida (peça oposta) ou só mudada de lugar.
fn movimento(st: &AsmState, e: &Estado) -> Option<Placement> {
    let (fonte, s) = (e.fonte?, e.sugestao()?);
    let (o, n) = st.asm.plano_do_espelho(e.plano.as_ref()?)?;
    if e.oposta() {
        // a malha já está no mundo: a reflexão inteira, que não é um giro, serve só ao desenho
        let eixo = |i: usize| {
            let mut d = [0.; 3];
            d[i] = 1.;
            espelho::refletir(d, [0.; 3], n)
        };
        return Some(Placement { origin: espelho::refletir([0.; 3], o, n), rot: [eixo(0), eixo(1), eixo(2)] });
    }
    let pl = st.asm.node(fonte)?.placement;
    Some(espelho::lugar_espelhado(&pl, (o, n), s.eixo, s.centro).then(&pl.inverse()))
}

/// Grava o espelho, com um desfazer. A peça oposta nasce aqui, na pasta da original.
pub fn aceitar(st: &mut AsmState) -> Result<Id, String> {
    let Some(e) = st.espelho.as_ref() else { return Err("nenhum espelho aberto".into()) };
    let fonte = e.fonte.ok_or("escolha a peça que vai ser espelhada")?;
    let plano = e.plano.ok_or("escolha uma face plana ou um plano para servir de espelho")?;
    let s = e.sugestao().ok_or_else(|| e.erro().unwrap_or("escolha a peça que vai ser espelhada").to_string())?;
    let (oposta, editando) = (e.oposta(), e.editando);
    let dir = st.dir();
    let arquivo = if oposta {
        let Some(NodeKind::Part { path }) = st.asm.node(fonte).map(|n| n.kind.clone()) else { return Err("escolha uma peça".into()) };
        let full = full_path(dir.as_deref(), &path);
        Some(espelho::caminho_ao_lado(&path, &espelho::peca_oposta(&full, &mut st.cache)?))
    } else {
        None
    };
    let r = Espelhado { id: editando.unwrap_or(Id(0)), nome: String::new(), fonte, copia: Id(0), plano, eixo: s.eixo, centro: s.centro, oposta };
    let mut nova = st.asm.clone();
    let id = nova.gravar_espelho(&r, arquivo)?;
    st.push_undo();
    st.asm = nova;
    st.espelho = None;
    st.sel = Some(id);
    st.solve();
    st.fantasma_novo = true;
    Ok(id)
}

fn concluir(app: &mut App) {
    let Some(st) = app.asm.as_mut() else { return };
    let oposta = st.espelho.as_ref().is_some_and(|e| e.oposta());
    match aceitar(st) {
        Ok(_) if oposta => app.toast(tr("Peça oposta criada ao lado da original, ligada a ela").to_string(), false),
        Ok(_) => {}
        Err(m) => app.toast(crate::i18n::tr_msg(&m).to_string(), true),
    }
}

fn receber(st: &mut AsmState, e: &mut Estado, p: Pick) -> Result<(), String> {
    if e.alvo == Alvo::Peca {
        let (Pick::Face { body, .. } | Pick::Edge { body, .. } | Pick::Vertex { body, .. }) = p else { return Ok(()) };
        let Some(c) = st.comp_de(body) else { return Ok(()) };
        if !st.asm.node(c).is_some_and(|n| matches!(n.kind, NodeKind::Part { .. })) {
            return Err("escolha uma peça: para espelhar um subconjunto, abra-o e espelhe as peças dele".into());
        }
        if st.asm.espelhados.iter().any(|x| x.copia == c && Some(x.id) == e.editando) {
            return Err("esta é a cópia do próprio espelho: escolha a original".into());
        }
        e.fonte = Some(c);
        if e.plano.is_none() {
            e.alvo = Alvo::Plano;
        }
    } else {
        let r = st.mate_ref(p)?;
        if !matches!(r.geom, Geom::Plane { .. }) {
            return Err("escolha uma face plana ou um plano para servir de espelho".into());
        }
        e.plano = Some(r);
    }
    ler(st, e);
    Ok(())
}

pub fn apos_viewport(app: &mut App) -> bool {
    if !app.asm.as_ref().is_some_and(|s| s.espelho.is_some()) {
        return false;
    }
    let picks = std::mem::take(&mut app.picks);
    let st = app.asm.as_mut().expect("montagem aberta");
    let Some(mut e) = st.espelho.take() else { return true };
    let mut aviso = None;
    for p in picks {
        if let Err(m) = receber(st, &mut e, p) {
            aviso = Some(m);
        }
        st.fantasma_novo = true;
    }
    st.espelho = Some(e);
    if let Some(m) = aviso {
        app.toast(crate::i18n::tr_msg(&m).to_string(), true);
    }
    true
}

pub fn teclas(app: &mut App, ctx: &egui::Context) {
    if !app.asm.as_ref().is_some_and(|s| s.espelho.is_some()) || ctx.egui_wants_keyboard_input() {
        return;
    }
    let (enter, esc) = ctx.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, egui::Key::Enter), i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)));
    if esc {
        cancelar(app.asm.as_mut().expect("montagem aberta"));
    } else if enter {
        concluir(app);
    }
}

fn caixa(ui: &mut egui::Ui, e: &mut Estado, alvo: Alvo, rotulo: &str, texto: String, dica: &str) {
    ui.horizontal(|ui| {
        ui.label(tr(rotulo));
        let ativa = e.alvo == alvo;
        let cor = if ativa { crate::theme::accent(ui.visuals()) } else { ui.visuals().weak_text_color() };
        let b = egui::Button::new(RichText::new(texto).color(cor)).stroke(Stroke::new(if ativa { 1.5 } else { 0.5 }, cor)).min_size(egui::vec2(170., 22.));
        if ui.add(b).on_hover_text(tr(dica)).clicked() {
            e.alvo = alvo;
        }
    });
}

/// Nome do plano escolhido: o da origem, ou a peça de onde a face veio.
fn nome_do_plano(st: &AsmState, r: &MateRef) -> String {
    if r.comp != fenkra_montagem::ORIGEM {
        return format!("{} {}", tr("Face de"), st.asm.name_of(r.comp));
    }
    match r.geom {
        Geom::Plane { p, n } if r.viva.is_none() && p == [0.; 3] => match n.map(|v| v.abs().round() as i32) {
            [0, 0, 1] => "XY".into(),
            [0, 1, 0] => "XZ".into(),
            [1, 0, 0] => "YZ".into(),
            _ => tr("Plano da montagem").to_string(),
        },
        _ => tr("Plano da montagem").to_string(),
    }
}

fn conteudo(ui: &mut egui::Ui, st: &mut AsmState, e: &mut Estado) -> bool {
    let antes = (e.fonte, e.plano, e.modo);
    let t = e.fonte.map(|c| st.asm.name_of(c)).unwrap_or_else(|| tr("clique na peça").to_string());
    caixa(ui, e, Alvo::Peca, "Peça", t, "A peça que vai ganhar uma cópia do outro lado do espelho.");
    let t = e.plano.as_ref().map(|r| nome_do_plano(st, r)).unwrap_or_else(|| tr("clique numa face ou plano").to_string());
    caixa(ui, e, Alvo::Plano, "Espelho", t, "Face plana de uma peça ou plano da montagem. Mover ou mudar a peça dela leva a cópia junto.");
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Plano da montagem")).small().weak());
        for (nome, o) in [("XY", OriginPlane::XY), ("XZ", OriginPlane::XZ), ("YZ", OriginPlane::YZ)] {
            if ui.small_button(nome).on_hover_text(tr("Usa o plano da origem da montagem como espelho.")).clicked() {
                match st.mate_ref(Pick::Plane(PlaneRef::Origin(o))) {
                    Ok(r) => e.plano = Some(r),
                    Err(m) => st.aviso = Some((m, true)),
                }
            }
        }
    });
    crate::editor::section(ui, "Cópia");
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut e.modo, Modo::Automatico, tr("Automática")).on_hover_text(tr("Olha a peça: com plano de simetria usa o mesmo arquivo; sem ele, cria a peça oposta."));
        ui.selectable_value(&mut e.modo, Modo::MesmoArquivo, tr("Mesmo arquivo")).on_hover_text(tr("A cópia é a mesma peça, girada para o outro lado. Conta junto na lista de peças."));
        ui.selectable_value(&mut e.modo, Modo::PecaOposta, tr("Peça oposta")).on_hover_text(tr("Cria um arquivo novo com a forma refletida, ligado à original: editar uma muda a outra. Conta à parte na lista de peças."));
    });
    ler(st, e);
    if let Some(m) = e.erro() {
        ui.colored_label(crate::theme::st_err(), crate::i18n::tr_msg(&m).to_string());
    } else if let Some(s) = e.sugestao() {
        let (texto, aviso) = match (s.simetrica, e.oposta()) {
            (true, false) => ("A peça tem plano de simetria: a cópia usa o mesmo arquivo.", false),
            (true, true) => ("A peça tem plano de simetria: o mesmo arquivo já daria a imagem exata.", false),
            (false, true) => ("A peça não tem plano de simetria: a cópia é um arquivo novo, ligado à original.", false),
            (false, false) => ("A peça não tem plano de simetria: com o mesmo arquivo a cópia vai para o lugar certo, mas a forma não é a imagem no espelho.", true),
        };
        let cor = if aviso { crate::theme::st_warn() } else { ui.visuals().weak_text_color() };
        ui.add(egui::Label::new(RichText::new(tr(texto)).small().color(cor)).wrap());
    }
    ui.label(RichText::new(tr("Enter aceita, Esc cancela.")).small().weak());
    antes != (e.fonte, e.plano, e.modo)
}

pub fn painel(app: &mut App, ctx: &egui::Context, area: Rect) {
    if app.settings.bench != crate::settings::Bench::Montagem {
        return;
    }
    let Some(st) = app.asm.as_mut() else { return };
    let Some(mut e) = st.espelho.take() else { return };
    let cfg = Painel { nome: PAINEL.into(), titulo: tr("Espelhar componente").to_string(), padrao: paineis::ao_lado_da_arvore(area), largura: 300., redimensiona: false };
    let posicao = app.settings.painel(PAINEL, Encaixe::Esquerda);
    let (mut ok, mut nao, mut mudou) = (false, false, false);
    let motivo = match (e.fonte.is_some(), e.plano.is_some()) {
        _ if e.pronto() => None,
        (false, _) => Some("Falta escolher a peça."),
        (_, false) => Some("Falta escolher o plano."),
        _ => Some("Faltam escolhas, ou a prévia não coube. Veja as caixas abaixo."),
    };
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
    st.espelho = Some(e);
    if mudou {
        st.fantasma_novo = true;
    }
    if nao {
        cancelar(st);
    } else if ok {
        concluir(app);
    }
}

/// Fantasma da cópia, na cor de destaque.
pub fn na_cena(st: Option<&AsmState>, v: &egui::Visuals, cena: &mut crate::render::Scene) {
    let Some(st) = st else { return };
    let (Some(e), Some(vista)) = (st.espelho.as_ref(), st.view.as_ref()) else { return };
    let (Some(fonte), Some(mv)) = (e.fonte, movimento(st, e)) else { return };
    let c = crate::theme::accent(v);
    for b in vista.bodies.iter().filter(|b| b.collector == fonte) {
        let m = view::transformed(&b.mesh, &mv);
        for fi in 0..m.face_ranges.len() {
            crate::previa::face_fantasma(&mut cena.ghost, &m, fi, [c.r(), c.g(), c.b()]);
        }
    }
}

fn v3(p: V3) -> Vec3 {
    Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32)
}

/// Cantos do retângulo que mostra o espelho: no plano, em frente à peça, um pouco maior que ela.
fn cantos_do_espelho(centro: V3, raio: f64, (o, n): (V3, V3)) -> [V3; 4] {
    let meia = espelho::refletir(centro, o, n);
    let pe = [0, 1, 2].map(|i| (centro[i] + meia[i]) / 2.);
    let u = fenkra_montagem::any_perp(n);
    let w = fenkra_montagem::cross(n, u);
    [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(a, b)| [0, 1, 2].map(|i| pe[i] + (u[i] * a + w[i] * b) * raio))
}

/// O plano do espelho como um contorno e a linha que liga a peça à imagem.
pub fn overlay(app: &mut App, ui: &mut egui::Ui, rect: Rect, cam: &Camera) {
    if app.settings.bench != crate::settings::Bench::Montagem {
        return;
    }
    let Some(st) = app.asm.as_ref() else { return };
    let Some(e) = st.espelho.as_ref() else { return };
    let (Some(fonte), Some(plano)) = (e.fonte, e.plano.as_ref().and_then(|r| st.asm.plano_do_espelho(r))) else { return };
    let Some(vista) = app.result.as_ref() else { return };
    let malhas = || vista.bodies.iter().filter(move |b| b.collector == fonte).map(|b| &b.mesh);
    let Some(centro) = view::centro_caixa(malhas()) else { return };
    let longe = |p: &[f32]| (0..3).map(|i| (p[i] as f64 - centro[i]).powi(2)).sum::<f64>().sqrt();
    let raio = malhas().flat_map(|m| m.positions.chunks_exact(3)).map(longe).fold(1., f64::max) * 1.15;
    let painter = ui.painter_at(rect);
    let cor: Color32 = crate::theme::accent(ui.visuals());
    let pts: Vec<egui::Pos2> = cantos_do_espelho(centro, raio, plano).iter().filter_map(|p| cam.project(rect, v3(*p))).collect();
    if pts.len() == 4 {
        painter.add(egui::Shape::convex_polygon(pts, cor.gamma_multiply(0.08), Stroke::new(1.4, cor)));
    }
    if let (Some(a), Some(b)) = (cam.project(rect, v3(centro)), cam.project(rect, v3(espelho::refletir(centro, plano.0, plano.1)))) {
        painter.extend(egui::Shape::dashed_line(&[a, b], Stroke::new(1.2, cor), 6., 4.));
        painter.circle_filled(a, 3., cor);
        painter.circle_filled(b, 3., cor);
    }
}

/// Demonstração: a peça já escolhida e o plano YZ da montagem como espelho.
pub fn demo_com_plano(st: &mut AsmState) {
    let Ok(r) = st.mate_ref(Pick::Plane(PlaneRef::Origin(OriginPlane::YZ))) else { return };
    let Some(mut e) = st.espelho.take() else { return };
    e.plano = Some(r);
    ler(st, &mut e);
    st.espelho = Some(e);
    st.fantasma_novo = true;
}

/// Linha do espelho na árvore, junto das restrições.
pub fn linha_na_arvore(ui: &mut egui::Ui, st: &AsmState, e: &Espelhado, act: &mut Option<(Id, u8)>, new_sel: &mut Option<Id>) -> bool {
    crate::tree_ui::marca(ui);
    let texto = format!("⇋ {}  ({} → {})", e.nome, st.asm.name_of(e.fonte), st.asm.name_of(e.copia));
    let r = ui.selectable_label(st.sel == Some(e.id), RichText::new(texto).small()).on_hover_text(tr("Duplo clique abre o espelho de novo."));
    if st.sel == Some(e.id) {
        crate::tree_ui::achar(r.rect);
    }
    if r.double_clicked() {
        *act = Some((e.id, ACAO_EDITAR));
    } else if r.clicked() {
        *new_sel = Some(e.id);
    }
    let sobre = r.hovered();
    r.context_menu(|ui| {
        if ui.button(tr("Editar espelho")).clicked() {
            *act = Some((e.id, ACAO_EDITAR));
            ui.close();
        }
        if ui.button(tr("🗑 Apagar   Del")).on_hover_text(tr("Apaga o espelho e a cópia; a original fica.")).clicked() {
            *act = Some((e.id, ACAO_APAGAR));
            ui.close();
        }
    });
    sobre
}

#[cfg(test)]
mod tests {
    use super::*;
    use fenkra_montagem::Assembly;

    fn montagem() -> (AsmState, Id) {
        let mut a = Assembly::new("t");
        let s = a.add_component("S", NodeKind::Part { path: "x.fkp".into() }, Placement { origin: [15., 0., 0.], ..Default::default() }, None);
        let mut st = AsmState::new(a, None);
        st.sel = Some(s);
        (st, s)
    }

    fn com_plano(st: &mut AsmState, simetrica: bool) {
        let r = st.mate_ref(Pick::Plane(PlaneRef::Origin(OriginPlane::YZ))).unwrap();
        let e = st.espelho.as_mut().unwrap();
        e.leitura = Some((e.fonte.unwrap(), [1., 0., 0.], Ok(Sugestao { eixo: 0, centro: [2., 0., 0.], simetrica })));
        e.plano = Some(r);
    }

    /// A origem local fica em x = 15 e a peça é simétrica em x = 2: a imagem de 15 + 4 = 19 é −19.
    #[test]
    fn aceitar_cria_a_copia_com_um_desfazer_e_editar_mantem_a_mesma() {
        let (mut st, s) = montagem();
        abrir(&mut st);
        assert!(!st.espelho.as_ref().unwrap().pronto(), "falta o espelho");
        assert!(aceitar(&mut st).unwrap_err().contains("plana"));
        assert!(st.asm.espelhados.is_empty() && st.undo.is_empty());
        com_plano(&mut st, true);
        let id = aceitar(&mut st).unwrap();
        assert_eq!(st.undo.len(), 1);
        let c = st.asm.espelhados[0].copia;
        assert_eq!(st.asm.node(c).unwrap().placement.origin, [-19., 0., 0.]);
        assert_eq!(st.asm.espelhados[0].fonte, s);
        // desfazer tira a cópia; refazer devolve
        let depois = std::mem::replace(&mut st.asm, st.undo[0].clone());
        assert_eq!(st.asm.nodes.len(), 1);
        st.asm = depois;
        editar(&mut st, id);
        com_plano(&mut st, true);
        assert_eq!(aceitar(&mut st).unwrap(), id);
        assert_eq!(st.asm.espelhados[0].copia, c, "a cópia é a mesma: as restrições nela continuam");
        assert_eq!(st.asm.nodes.len(), 2);
    }

    #[test]
    fn automatico_segue_a_simetria_e_cancelar_nao_deixa_rastro() {
        let (mut st, _) = montagem();
        abrir(&mut st);
        com_plano(&mut st, false);
        assert!(st.espelho.as_ref().unwrap().oposta());
        st.espelho.as_mut().unwrap().modo = Modo::MesmoArquivo;
        assert!(!st.espelho.as_ref().unwrap().oposta());
        cancelar(&mut st);
        assert!(st.espelho.is_none() && st.asm.nodes.len() == 1 && st.undo.is_empty());
    }

    #[test]
    fn painel_desenha_em_todos_os_estados() {
        let ctx = egui::Context::default();
        let (mut st, _) = montagem();
        abrir(&mut st);
        for simetrica in [true, false] {
            com_plano(&mut st, simetrica);
            for modo in [Modo::Automatico, Modo::MesmoArquivo, Modo::PecaOposta] {
                let mut e = st.espelho.take().unwrap();
                e.modo = modo;
                let mut saida = ctx.run_ui(egui::RawInput::default(), |ui| {
                    conteudo(ui, &mut st, &mut e);
                });
                saida.textures_delta.clear();
                assert!(e.pronto());
                st.espelho = Some(e);
            }
        }
    }

    /// O retângulo fica no plano e em frente à peça: centro (10, 4, 0), espelho em x = 3.
    #[test]
    fn contorno_do_espelho_fica_no_plano() {
        let q = cantos_do_espelho([10., 4., 0.], 5., ([3., 0., 0.], [1., 0., 0.]));
        assert!(q.iter().all(|p| (p[0] - 3.).abs() < 1e-9));
        assert!((q.iter().map(|p| p[1]).sum::<f64>() / 4. - 4.).abs() < 1e-9);
    }
}
