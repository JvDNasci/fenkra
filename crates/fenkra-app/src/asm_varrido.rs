// SPDX-License-Identifier: LGPL-2.1-or-later
//! Painel Folga e envelope (B122): escolhe a junta e o curso, mede a folga em cada posição e guarda o
//! envelope do movimento. As contas moram em `fenkra_montagem::varrido`.
//!
//! Clicar no gráfico leva o mecanismo à posição e liga no 3D os dois pontos mais próximos. As posições de
//! antes voltam ao fechar, ao medir de novo e antes de gravar qualquer coisa.

use crate::app::{fmt, App};
use crate::asm_ui::AsmState;
use crate::editor::section;
use crate::i18n::tr;
use crate::paineis::{self, Encaixe, Painel};
use crate::render::{LineVertex, Scene};
use crate::ui_ext::dv;
use eframe::egui::{self, Rect, RichText};
use fenkra_core::Id;
use fenkra_montagem::kin;
use fenkra_montagem::varrido::{self, Arquivos, Curva, Movimento, Ponto, Receita, POSICOES};
use fenkra_montagem::Placement;
use glam::Vec3;

pub const PAINEL: &str = "folga_envelope";
/// O enquadramento do ponto crítico mostra pelo menos isto em volta (mm).
const MARGEM_MIN: f32 = 30.;
const ALFA: f32 = 0.18;
/// Intervalo entre duas conferências do que ficou desatualizado (s): elas olham os arquivos das peças.
const CONFERIR: f64 = 1.;

/// O que foi medido, com a receita e o retrato da montagem de então.
struct Medida {
    receita: Receita,
    movimento: Movimento,
    curva: Curva,
    assinatura: String,
}

pub struct Estado {
    receita: Option<Receita>,
    /// não medir o par ligado por junta
    sem_junta: bool,
    medida: Option<Medida>,
    medida_velha: bool,
    /// posição mostrada: índice na curva
    escolhido: Option<usize>,
    /// posições de antes de mostrar um ponto do curso
    repouso: Vec<(Id, Placement)>,
    erro: Option<String>,
    /// envelopes cuja montagem mudou depois
    velhos: Vec<Id>,
    conferido: f64,
    arquivos: Arquivos,
}

impl Default for Estado {
    fn default() -> Self {
        Estado { receita: None, sem_junta: true, medida: None, medida_velha: false, escolhido: None, repouso: vec![], erro: None, velhos: vec![], conferido: f64::NEG_INFINITY, arquivos: Arquivos::default() }
    }
}

/// Juntas que dá para percorrer, com os seus movimentos.
fn juntas(st: &AsmState) -> Vec<(&kin::Joint, Vec<kin::Grau>)> {
    let graus = |j: &kin::Joint| j.kind.graus().iter().copied().filter(|g| *g != kin::Grau::Inclinacao).collect::<Vec<_>>();
    st.asm.joints.iter().filter(|j| !j.suppressed).map(|j| (j, graus(j))).filter(|(_, g)| !g.is_empty()).collect()
}

pub fn abrir(st: &mut AsmState) {
    let mut est = st.varrido.take().unwrap_or_default();
    // a junta escolhida na árvore é a do curso; sem ela, a primeira
    let lista = juntas(st);
    let quer = lista.iter().find(|(j, _)| Some(j.id) == st.sel);
    if let Some((j, g)) = quer.or(if est.receita.is_none() { lista.first() } else { None }) {
        est.receita = Some(Receita::nova(j, g[0]));
    }
    st.varrido = Some(est);
}

/// Devolve o mecanismo ao lugar de antes de mostrar um ponto do curso.
fn repor(st: &mut AsmState, est: &mut Estado) {
    est.escolhido = None;
    if est.repouso.is_empty() {
        return;
    }
    for (id, p) in est.repouso.drain(..) {
        if let Some(n) = st.asm.node_mut(id) {
            n.placement = p;
        }
    }
    st.dirty = true;
}

pub fn fechar(st: &mut AsmState) {
    if let Some(mut est) = st.varrido.take() {
        repor(st, &mut est);
    }
    st.fantasma_novo = true;
}

/// Antes de salvar, desfazer ou refazer: o arquivo guarda o mecanismo onde a pessoa o deixou, não o ponto do gráfico em vista.
pub fn antes_de_salvar(st: &mut AsmState) {
    if let Some(mut est) = st.varrido.take() {
        repor(st, &mut est);
        st.varrido = Some(est);
        st.fantasma_novo = true;
    }
}

fn medir(st: &mut AsmState, est: &mut Estado) -> Result<(), String> {
    repor(st, est);
    est.medida = None;
    let r = est.receita.clone().ok_or("escolha uma junta")?;
    let dir = st.dir();
    let movimento = varrido::amostrar(&st.asm, &r)?;
    let curva = varrido::folga(&st.asm, dir.as_deref(), &mut st.cache, &r, &movimento, est.sem_junta)?;
    let assinatura = varrido::assinatura_da_folga(&st.asm, dir.as_deref(), &r, &movimento.moveis, &mut est.arquivos);
    est.medida = Some(Medida { receita: r, movimento, curva, assinatura });
    est.medida_velha = false;
    Ok(())
}

/// Cria o envelope da receita, ou refaz o de id `qual`. Um desfazer.
fn gerar(st: &mut AsmState, est: &mut Estado, qual: Option<Id>) -> Result<Id, String> {
    repor(st, est);
    let velho = qual.and_then(|id| st.asm.envelopes.iter().find(|e| e.id == id));
    let r = velho.map(|e| e.receita.clone()).or(est.receita.clone()).ok_or("escolha uma junta")?;
    let nome = match (velho, st.asm.joints.iter().find(|j| j.id == r.junta)) {
        (Some(e), _) => e.nome.clone(),
        (None, j) => format!("{} · {}", tr("Envelope"), j.map(|j| j.name.as_str()).unwrap_or_default()),
    };
    let dir = st.dir();
    let m = varrido::amostrar(&st.asm, &r)?;
    if qual.is_some() && m.parou.is_some() {
        return Err("o mecanismo não faz mais o curso inteiro deste envelope: crie outro com o curso novo".into());
    }
    let mut e = varrido::envelope(&st.asm, dir.as_deref(), &mut st.cache, &r, &m, &nome)?;
    if let Some(v) = m.parou {
        // a receita guarda o curso que foi mesmo percorrido
        e.receita.ate = v;
        e.receita.posicoes = m.quadros.len();
        e.assinatura = varrido::assinatura(&st.asm, dir.as_deref(), &e.receita, &mut est.arquivos);
    }
    e.id = qual.unwrap_or(e.id);
    st.push_undo();
    let id = st.asm.gravar_envelope(e);
    est.velhos.retain(|v| *v != id);
    st.fantasma_novo = true;
    Ok(id)
}

fn excluir(st: &mut AsmState, est: &mut Estado, id: Id) {
    repor(st, est);
    st.push_undo();
    st.asm.envelopes.retain(|e| e.id != id);
    st.fantasma_novo = true;
}

/// Leva o mecanismo à posição `i` da curva e devolve a caixa para enquadrar.
fn mostrar_ponto(st: &mut AsmState, est: &mut Estado, i: usize) -> Option<(Vec3, Vec3)> {
    let m = est.medida.as_ref()?;
    let (p, q) = (m.curva.pontos.get(i)?, m.movimento.quadros.get(i)?);
    if est.repouso.is_empty() {
        est.repouso = m.movimento.moveis.iter().filter_map(|id| st.asm.node(*id).map(|n| (*id, n.placement))).collect();
    }
    for id in &m.movimento.moveis {
        if let (Some(n), Some(l)) = (st.asm.node_mut(*id), q.lugares.get(id)) {
            n.placement = *l;
        }
    }
    est.escolhido = Some(i);
    st.dirty = true;
    st.fantasma_novo = true;
    let v = |p: [f64; 3]| Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32);
    let (a, b) = (v(p.pontos[0]), v(p.pontos[1]));
    let folga = Vec3::splat(((b - a).length() * 0.8).max(MARGEM_MIN));
    Some((a.min(b) - folga, a.max(b) + folga))
}

fn conferir(st: &AsmState, est: &mut Estado, agora: f64) {
    if agora - est.conferido < CONFERIR {
        return;
    }
    est.conferido = agora;
    let dir = st.dir();
    est.velhos = st.asm.envelopes.iter().filter(|e| varrido::assinatura(&st.asm, dir.as_deref(), &e.receita, &mut est.arquivos) != e.assinatura).map(|e| e.id).collect();
    if let Some(m) = &est.medida {
        est.medida_velha = varrido::assinatura_da_folga(&st.asm, dir.as_deref(), &m.receita, &m.movimento.moveis, &mut est.arquivos) != m.assinatura;
    }
}

enum Acao {
    Fechar,
    Medir,
    Criar,
    Refazer(Id),
    Excluir(Id),
    Gravar(Id),
    Ver(Id, bool),
    Ponto(usize),
    Repor,
}

fn curso_ui(ui: &mut egui::Ui, st: &AsmState, est: &mut Estado) {
    section(ui, "Movimento");
    let lista = juntas(st);
    let Some(r) = est.receita.as_mut() else {
        ui.label(tr("A montagem não tem junta que se mova. Crie uma em Juntas."));
        return;
    };
    let atual = lista.iter().find(|(j, _)| j.id == r.junta);
    let mut nova = None;
    ui.horizontal(|ui| {
        ui.label(tr("Junta"));
        egui::ComboBox::from_id_salt("varrido_junta").selected_text(atual.map_or(tr("escolha uma junta"), |(j, _)| j.name.as_str())).show_ui(ui, |ui| {
            for (j, g) in &lista {
                if ui.selectable_label(j.id == r.junta, &j.name).clicked() && j.id != r.junta {
                    nova = Some(Receita::nova(j, g[0]));
                }
            }
        });
    })
    .response
    .on_hover_text(tr("A junta que faz o movimento. As outras peças acompanham pelo solucionador."));
    if let Some((j, g)) = atual.filter(|(_, g)| g.len() > 1) {
        ui.horizontal(|ui| {
            for grau in g {
                if ui.selectable_label(r.grau == *grau, tr(grau.label())).clicked() && r.grau != *grau {
                    nova = Some(Receita::nova(j, *grau));
                }
            }
        });
    }
    if let Some(n) = nova {
        *r = Receita { posicoes: r.posicoes, precisao: r.precisao, ..n };
    }
    let u = r.grau.unidade();
    ui.add(dv(&mut r.de).speed(0.5).suffix(u).rotulo(tr("De")).dica(tr("Valor da junta no começo do curso.")));
    ui.add(dv(&mut r.ate).speed(0.5).suffix(u).rotulo(tr("Até")).dica(tr("Valor da junta no fim do curso.")));
    ui.add(dv(&mut r.posicoes).speed(0.2).range(POSICOES).rotulo(tr("Posições")).dica(tr("Quantas posições do curso são medidas. Mais posições, resposta mais fina e conta mais longa.")));
    ui.add(dv(&mut r.precisao).speed(0.01).range(0.005..=5.0).suffix(" mm").rotulo(tr("Precisão da malha")).dica(tr("Quanto a malha das faces curvas pode se afastar da peça.")));
    let moveis: Vec<(Id, String)> = st.asm.nodes.iter().filter(|n| !n.fixed && !matches!(n.kind, fenkra_montagem::NodeKind::Group)).map(|n| (n.id, n.name.clone())).collect();
    ui.horizontal(|ui| {
        ui.label(tr("Envelope de"));
        let nome = r.pecas.first().and_then(|p| moveis.iter().find(|m| m.0 == *p)).map_or(tr("todas as que se movem"), |m| m.1.as_str());
        egui::ComboBox::from_id_salt("varrido_peca").selected_text(nome).show_ui(ui, |ui| {
            if ui.selectable_label(r.pecas.is_empty(), tr("todas as que se movem")).clicked() {
                r.pecas.clear();
            }
            for (id, n) in &moveis {
                if ui.selectable_label(r.pecas.contains(id), n).clicked() {
                    r.pecas = vec![*id];
                }
            }
        });
    });
}

fn texto_do_ponto(p: &Ponto, unidade: &str) -> String {
    let medida = if p.comum > 0. { format!("{} {} mm³", tr("interferência de"), fmt(p.comum)) } else { format!("{} {} mm", tr("folga de"), fmt(p.folga)) };
    format!("{medida} {} {}{unidade}\n{} × {}", tr("em"), fmt(p.valor), p.a.nome, p.b.nome)
}

/// Folga em cada posição, com o eixo do curso embaixo. Devolve a posição clicada.
fn grafico(ui: &mut egui::Ui, m: &Medida, escolhido: Option<usize>) -> Option<usize> {
    let pts = &m.curva.pontos;
    let unidade = m.receita.grau.unidade();
    let largura = ui.available_width().min(ui.clip_rect().right() - ui.cursor().left() - 10.).max(160.);
    let (r, resp) = ui.allocate_exact_size(egui::vec2(largura, 140.), egui::Sense::click_and_drag());
    let p = ui.painter_at(r);
    let vis = ui.visuals();
    p.rect_filled(r, 4., vis.extreme_bg_color);
    let fonte = egui::FontId::proportional(11.);
    let (fraco, texto) = (vis.weak_text_color(), vis.text_color());
    let grade = egui::Stroke::new(0.5, vis.widgets.noninteractive.bg_stroke.color);
    let area = Rect::from_min_max(r.min + egui::vec2(42., 8.), r.max - egui::vec2(10., 18.));
    let (v0, v1) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), q| (a.min(q.valor), b.max(q.valor)));
    let topo = pts.iter().map(|q| q.folga).fold(0f64, f64::max).max(1e-3);
    let em = |v: f64, f: f64| egui::pos2(area.left() + ((v - v0) / (v1 - v0).max(1e-12)) as f32 * area.width(), area.bottom() - (f / topo) as f32 * area.height());
    for y in crate::asm_estudo::marcas(0., topo, 4) {
        let a = em(v0, y);
        p.line_segment([a, egui::pos2(area.right(), a.y)], grade);
        p.text(egui::pos2(area.left() - 4., a.y), egui::Align2::RIGHT_CENTER, fmt(y), fonte.clone(), fraco);
    }
    for x in crate::asm_estudo::marcas(v0, v1, 5) {
        let a = em(x, 0.);
        p.line_segment([egui::pos2(a.x, area.top()), a], grade);
        p.text(egui::pos2(a.x, area.bottom() + 3.), egui::Align2::CENTER_TOP, format!("{}{}", fmt(x), unidade.trim()), fonte.clone(), fraco);
    }
    p.add(egui::Shape::line(pts.iter().map(|q| em(q.valor, q.folga)).collect(), egui::Stroke::new(1.8, crate::theme::accent(vis))));
    for q in pts.iter().filter(|q| q.comum > 0.) {
        p.circle_filled(em(q.valor, 0.), 2.5, crate::theme::st_err());
    }
    let c = &pts[m.curva.critico];
    p.circle_stroke(em(c.valor, c.folga), 5., egui::Stroke::new(1.6, if c.comum > 0. { crate::theme::st_err() } else { texto }));
    if let Some(q) = escolhido.and_then(|i| pts.get(i)) {
        let x = em(q.valor, 0.).x;
        p.line_segment([egui::pos2(x, area.top()), egui::pos2(x, area.bottom())], egui::Stroke::new(1., texto));
        p.circle_filled(em(q.valor, q.folga), 3.5, texto);
    }
    let perto = |x: f32| (0..pts.len()).min_by(|a, b| (em(pts[*a].valor, 0.).x - x).abs().total_cmp(&(em(pts[*b].valor, 0.).x - x).abs()));
    let alvo = resp.interact_pointer_pos().filter(|_| resp.clicked() || resp.dragged()).and_then(|q| perto(q.x));
    if let Some(i) = resp.hover_pos().and_then(|q| perto(q.x)) {
        resp.on_hover_text(texto_do_ponto(&pts[i], unidade));
    }
    alvo.filter(|i| Some(*i) != escolhido)
}

fn folga_ui(ui: &mut egui::Ui, est: &mut Estado, acao: &mut Option<Acao>) {
    section(ui, "Folga ao longo do curso");
    ui.checkbox(&mut est.sem_junta, tr("Não medir peças ligadas por junta")).on_hover_text(tr("O pino e o furo da junta se tocam de propósito. Os pares ignorados em Interferências também ficam de fora."));
    if ui.add_enabled(est.receita.is_some(), egui::Button::new(RichText::new(tr("Medir folga")).strong())).clicked() {
        *acao = Some(Acao::Medir);
    }
    let Some(m) = &est.medida else { return };
    if est.medida_velha || est.receita.as_ref().is_some_and(|r| Receita { pecas: vec![], ..r.clone() } != Receita { pecas: vec![], ..m.receita.clone() }) {
        ui.label(RichText::new(tr("o curso ou a montagem mudou: meça de novo")).small().color(crate::theme::st_warn()));
    }
    let u = m.receita.grau.unidade();
    if let Some(v) = m.movimento.parou {
        ui.label(RichText::new(format!("{} {}{u}", tr("O mecanismo parou em"), fmt(v))).small().color(crate::theme::st_warn()));
    }
    ui.label(RichText::new(format!("{} (mm) · {} {}", tr("Folga mínima"), m.curva.pares, tr("pares medidos"))).small());
    if let Some(i) = grafico(ui, m, est.escolhido) {
        *acao = Some(Acao::Ponto(i));
    }
    let c = &m.curva.pontos[m.curva.critico];
    let cor = if c.comum > 0. { crate::theme::st_err() } else { ui.visuals().text_color() };
    let botao = ui.selectable_label(est.escolhido == Some(m.curva.critico), RichText::new(format!("{}: {}", tr("Ponto crítico"), texto_do_ponto(c, u))).color(cor));
    if botao.on_hover_text(tr("Leva o mecanismo até lá e mostra os dois pontos mais próximos.")).clicked() {
        *acao = Some(if est.escolhido == Some(m.curva.critico) { Acao::Repor } else { Acao::Ponto(m.curva.critico) });
    }
    if let Some(q) = est.escolhido.filter(|i| *i != m.curva.critico).and_then(|i| m.curva.pontos.get(i)) {
        ui.label(RichText::new(format!("{}: {}", tr("Mostrando"), texto_do_ponto(q, u))).small());
    }
    if est.escolhido.is_some() && ui.small_button(tr("Voltar à posição de antes")).clicked() {
        *acao = Some(Acao::Repor);
    }
    ui.label(RichText::new(format!("{} {} mm. {}", tr("Medida entre malhas: em faces curvas a folga real pode ser menor em até"), fmt(2. * m.receita.precisao), tr("Entre duas posições medidas nada é conferido."))).weak().small());
}

fn envelopes_ui(ui: &mut egui::Ui, st: &AsmState, est: &Estado, acao: &mut Option<Acao>) {
    section(ui, "Envelope do movimento");
    if ui.add_enabled(est.receita.is_some(), egui::Button::new(RichText::new(tr("Criar envelope")).strong())).on_hover_text(tr("Une as posições do curso numa malha leve, guardada na montagem.")).clicked() {
        *acao = Some(Acao::Criar);
    }
    for e in &st.asm.envelopes {
        ui.horizontal(|ui| {
            let mut ver = e.visivel;
            if ui.checkbox(&mut ver, &e.nome).on_hover_text(tr("Mostrar ou ocultar no 3D")).changed() {
                *acao = Some(Acao::Ver(e.id, ver));
            }
        });
        ui.label(RichText::new(format!("{} mm³ · {} {} mm", fmt(e.volume), tr("erro da amostragem até"), fmt(e.erro))).weak().small());
        if est.velhos.contains(&e.id) {
            ui.label(RichText::new(tr("a montagem mudou depois deste envelope")).small().color(crate::theme::st_warn()));
        }
        ui.horizontal(|ui| {
            if ui.small_button(tr("Atualizar")).on_hover_text(tr("Refaz a malha com o mesmo curso.")).clicked() {
                *acao = Some(Acao::Refazer(e.id));
            }
            if ui.small_button(tr("Gravar STL")).clicked() {
                *acao = Some(Acao::Gravar(e.id));
            }
            if ui.small_button(tr("Excluir envelope")).clicked() {
                *acao = Some(Acao::Excluir(e.id));
            }
        });
    }
}

fn gravar_stl(st: &AsmState, id: Id) -> Result<Option<std::path::PathBuf>, String> {
    let e = st.asm.envelopes.iter().find(|e| e.id == id).ok_or("o envelope não existe mais")?;
    let mut malha = e.ler_malha()?;
    malha.nome = e.nome.clone();
    let mut dlg = crate::dialogo_dono::novo().add_filter("STL", &["stl"]).set_file_name("envelope.stl");
    if let Some(d) = st.dir() {
        dlg = dlg.set_directory(d);
    }
    let Some(p) = dlg.save_file() else { return Ok(None) };
    let mut cena = fenkra_malha::Cena::default();
    cena.raiz_com(malha);
    fenkra_malha::escrever(&p, &fenkra_malha::stl::gravar(&cena, true, 1.)).map_err(|e| e.to_string())?;
    Ok(Some(p))
}

/// Painel livre, aberto até a pessoa concluir.
pub fn painel(app: &mut App, ctx: &egui::Context, area: Rect) {
    if app.settings.bench != crate::settings::Bench::Montagem {
        return;
    }
    let Some(st) = app.asm.as_mut() else { return };
    let Some(mut est) = st.varrido.take() else { return };
    conferir(st, &mut est, ctx.input(|i| i.time));
    let cfg = Painel { nome: PAINEL.into(), titulo: tr("Folga e envelope").to_string(), padrao: paineis::abaixo_do_cubo(area, 340.), largura: 340., redimensiona: true };
    let posicao = app.settings.painel(PAINEL, Encaixe::Direita);
    let mut acao = None;
    let saida = paineis::mostrar(ctx, area, &cfg, posicao, |ui| {
        if crate::app::done_bar(ui) {
            acao = Some(Acao::Fechar);
        }
        egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
            curso_ui(ui, st, &mut est);
            if let Some(e) = &est.erro {
                ui.label(RichText::new(crate::i18n::tr_msg(&e).to_string()).color(crate::theme::st_err()));
            }
            folga_ui(ui, &mut est, &mut acao);
            envelopes_ui(ui, st, &est, &mut acao);
        });
    });
    if let Some(p) = saida.movido {
        app.settings.guardar_painel(PAINEL, p);
    }
    let Some(st) = app.asm.as_mut() else { return };
    let (mut caixa, mut aviso) = (None, None);
    match acao {
        Some(Acao::Fechar) => {
            st.varrido = Some(est);
            fechar(st);
            return;
        }
        Some(Acao::Medir) => {
            est.erro = medir(st, &mut est).err();
            if let Some(i) = est.medida.as_ref().map(|m| m.curva.critico) {
                caixa = mostrar_ponto(st, &mut est, i);
            }
        }
        Some(Acao::Criar) => est.erro = gerar(st, &mut est, None).err(),
        Some(Acao::Refazer(id)) => est.erro = gerar(st, &mut est, Some(id)).err(),
        Some(Acao::Excluir(id)) => excluir(st, &mut est, id),
        Some(Acao::Gravar(id)) => match gravar_stl(st, id) {
            Ok(Some(p)) => aviso = Some((format!("{} {}", tr("Envelope gravado em"), p.display()), false)),
            Ok(None) => {}
            Err(e) => aviso = Some((crate::i18n::tr_msg(&e).to_string(), true)),
        },
        Some(Acao::Ver(id, v)) => {
            if let Some(e) = st.asm.envelopes.iter_mut().find(|e| e.id == id) {
                e.visivel = v;
            }
            st.modified = true;
            st.fantasma_novo = true;
        }
        Some(Acao::Ponto(i)) => caixa = mostrar_ponto(st, &mut est, i),
        Some(Acao::Repor) => {
            repor(st, &mut est);
            st.fantasma_novo = true;
        }
        None => {}
    }
    st.varrido = Some(est);
    if let Some(b) = caixa {
        app.enquadrar_caixa(b);
    }
    if let Some((t, ruim)) = aviso {
        app.toast(t, ruim);
    }
}

/// Envelopes visíveis como corpos translúcidos e, com um ponto do curso escolhido, a ligação entre os dois
/// pontos mais próximos.
pub fn na_cena(st: Option<&AsmState>, v: &egui::Visuals, s: &mut Scene) {
    let Some(st) = st else { return };
    let c = v.weak_text_color();
    for e in st.asm.envelopes.iter().filter(|e| e.visivel) {
        // malha ilegível não derruba a vista: o painel e a gravação dizem o erro
        if let Ok(m) = e.ler_malha() {
            crate::previa::malha_fantasma(&mut s.ghost, &fenkra_solidos::corpo_malha::exibicao(&m), [c.r(), c.g(), c.b()], ALFA);
        }
    }
    let Some(est) = &st.varrido else { return };
    let Some(p) = est.escolhido.and_then(|i| est.medida.as_ref()?.curva.pontos.get(i)) else { return };
    ligar(p, if p.comum > 0. { crate::theme::st_err() } else { crate::theme::accent(v) }, s);
}

fn ligar(p: &Ponto, cor: egui::Color32, s: &mut Scene) {
    let col = [cor.r(), cor.g(), cor.b()].map(|x| f32::from(x) / 255.);
    let col = [col[0], col[1], col[2], 1.];
    let mut seg = |a: [f64; 3], b: [f64; 3]| s.overlay.extend([a, b].map(|q| LineVertex { pos: q.map(|x| x as f32), col }));
    seg(p.pontos[0], p.pontos[1]);
    // cruz em cada ponta: com folga perto de zero a ligação sozinha não aparece
    for q in p.pontos {
        for e in 0..3 {
            let mut d = [0.; 3];
            d[e] = 2.;
            seg([q[0] - d[0], q[1] - d[1], q[2] - d[2]], [q[0] + d[0], q[1] + d[1], q[2] + d[2]]);
        }
    }
}

/// `FENKRA_DEMO_ASM=varrido` / `varrido_envelope`: a placa de cima gira 90° em volta do furo e passa perto
/// de uma placa fixa; no segundo caso o envelope já está criado.
pub fn demo(st: &mut AsmState, nome: &str) {
    use fenkra_montagem::kin::{JFrame, JRef, JointKind};
    let ids: Vec<Id> = st.asm.nodes.iter().filter(|n| !matches!(n.kind, fenkra_montagem::NodeKind::Group)).map(|n| n.id).collect();
    let [base, braco] = ids[..] else { return };
    // o canto mais longe tem raio 1 com centro a raiz(107² + 59²) = 122,19 mm do furo e aponta para baixo
    // no meio do giro: chega a y = 24 - 123,19 = -99,19, e a placa fixa começa em -103,5, a 4,31 mm
    let perto = st.asm.add_component("Placa fixa", fenkra_montagem::NodeKind::Part { path: "placa.fkp".into() }, Placement { origin: [48., -139.5, 12.], ..Default::default() }, None);
    for id in [base, perto] {
        if let Some(n) = st.asm.node_mut(id) {
            n.fixed = true;
        }
    }
    if let Some(n) = st.asm.node_mut(braco) {
        n.placement = Placement { origin: [0., 0., 12.], ..Default::default() };
    }
    let em = |z: f64| JFrame::from_axis([48., 24., z], [0., 0., 1.]);
    let j = st.asm.add_joint(JointKind::Revolute, JRef { comp: base, frame: em(12.) }, JRef { comp: braco, frame: em(0.) });
    st.sel = Some(j);
    st.dirty = true;
    abrir(st);
    let Some(mut est) = st.varrido.take() else { return };
    if let Some(r) = est.receita.as_mut() {
        (r.de, r.ate, r.posicoes) = (0., 90., 46);
    }
    // o envelope repete a malha inteira da peça em cada posição: com 46 a placa filetada passa do
    // limite de triângulos
    if let Some(r) = est.receita.as_mut().filter(|_| nome == "varrido_envelope") {
        (r.posicoes, r.precisao) = (19, 0.5);
    }
    est.erro = if nome == "varrido_envelope" { gerar(st, &mut est, None).err() } else { medir(st, &mut est).err() };
    if let Some(i) = est.medida.as_ref().map(|m| m.curva.critico) {
        mostrar_ponto(st, &mut est, i);
    }
    st.varrido = Some(est);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn estado(nome: &str) -> (AsmState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("fenkra_folga_ui_{nome}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("placa.fkp"), fenkra_solidos::example_document().to_json()).unwrap();
        let mut a = fenkra_montagem::Assembly::new("t");
        for n in ["Base", "Braço"] {
            a.add_component(n, fenkra_montagem::NodeKind::Part { path: "placa.fkp".into() }, Placement::default(), None);
        }
        (AsmState::new(a, Some(dir.join("t.fka"))), dir)
    }

    fn lugares(st: &AsmState) -> Vec<Placement> {
        st.asm.nodes.iter().map(|n| n.placement).collect()
    }

    #[test]
    fn ponto_critico_leva_o_mecanismo_e_fechar_devolve() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let (mut st, dir) = estado("critico");
        demo(&mut st, "varrido");
        let est = st.varrido.as_ref().expect("painel aberto");
        assert_eq!(est.erro, None);
        let m = est.medida.as_ref().expect("medida");
        let c = &m.curva.pontos[m.curva.critico];
        // a placa tem 120 x 72 e filete de 1 mm em todas as arestas: o centro do canto fica em (-59, -35),
        // a raiz(107² + 59²) = 122,188 do furo (48, 24), no ângulo 180 + atan(59/107) = 208,87°. Aponta para
        // baixo com 61,13° de giro, e a folga exata ali é 103,5 + 24 - 122,188 - 1 = 4,312 mm. As posições
        // medidas (de 2 em 2 graus) somam até 0,02 e a malha do canto até 0,1 (a precisão)
        assert!(c.comum == 0. && c.folga > 4.31 && c.folga < 4.44, "{}", c.folga);
        assert!((c.valor - 61.13).abs() < 2.1, "{}", c.valor);
        let braco = est.repouso[0].1;
        assert_ne!(st.asm.node(est.repouso[0].0).unwrap().placement, braco, "o mecanismo está no ponto crítico");
        antes_de_salvar(&mut st);
        assert_eq!(lugares(&st)[1], braco, "o arquivo não guarda o ponto em vista");
        fechar(&mut st);
        assert!(st.varrido.is_none());
        assert_eq!(lugares(&st)[1], braco);
        assert!(st.undo.is_empty(), "olhar não entra no desfazer");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn envelope_entra_com_um_desfazer_e_desfazer_o_tira() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let (mut st, dir) = estado("envelope");
        demo(&mut st, "varrido_envelope");
        assert_eq!(st.varrido.as_ref().unwrap().erro, None);
        assert_eq!((st.asm.envelopes.len(), st.undo.len()), (1, 1));
        let mut s = Scene::default();
        na_cena(Some(&st), &egui::Visuals::light(), &mut s);
        assert!(!s.ghost.is_empty(), "o envelope aparece na vista");
        let id = st.asm.envelopes[0].id;
        let mut est = st.varrido.take().unwrap();
        gerar(&mut st, &mut est, Some(id)).unwrap();
        assert_eq!((st.asm.envelopes.len(), st.undo.len()), (1, 2), "atualizar não cria outro");
        excluir(&mut st, &mut est, id);
        assert!(st.asm.envelopes.is_empty());
        assert_eq!(st.undo.last().unwrap().envelopes.len(), 1, "o desfazer traz o envelope de volta");
        assert!(st.undo[0].envelopes.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn sem_junta_o_painel_diz_o_que_falta() {
        let mut st = AsmState::new(fenkra_montagem::Assembly::new("t"), None);
        abrir(&mut st);
        let mut est = st.varrido.take().unwrap();
        assert!(est.receita.is_none());
        assert!(medir(&mut st, &mut est).unwrap_err().contains("escolha uma junta"));
        let ctx = egui::Context::default();
        let mut acao = None;
        let mut saida = ctx.run_ui(egui::RawInput::default(), |ui| {
            curso_ui(ui, &st, &mut est);
            folga_ui(ui, &mut est, &mut acao);
            envelopes_ui(ui, &st, &est, &mut acao);
        });
        saida.textures_delta.clear();
        assert!(acao.is_none());
    }
}
