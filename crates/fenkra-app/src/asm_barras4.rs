// SPDX-License-Identifier: LGPL-2.1-or-later
//! Painel Mecanismo de barras (B674): a pessoa diz o que quer da saída, o programa sorteia milhares de
//! proporções, mostra a estatística e as melhores propostas. A proposta mexe no 3D antes de existir, e o
//! botão cria as peças e as juntas na montagem.
//!
//! As contas são de `fenkra_montagem::barras4` e as peças de `barras4_pecas`, as mesmas da linha de comando.

use crate::app::{fmt, App};
use crate::asm_ui::AsmState;
use crate::editor::section;
use crate::i18n::tr;
use crate::paineis::{self, Encaixe, Painel};
use crate::render::{LineVertex, MeshVertex, Scene};
use crate::ui_ext::dv;
use eframe::egui::{self, Color32, Rect, RichText};
use fenkra_core::Id;
use fenkra_montagem::barras4::{self, Cinco, Classe, Estatistica, Medida, Pedido, Posicao, Quatro, Volta};
use fenkra_montagem::barras4_pecas::{self, Medidas, Receita};
use fenkra_montagem::{cross, norm, sub, unit, V3};
use glam::Vec3;
use std::path::PathBuf;

pub const PAINEL: &str = "mecanismo_barras";
/// Propostas guardadas do sorteio.
const PROPOSTAS: usize = 6;
/// Posições da curva numa volta.
const POSICOES: usize = 180;
const ALFA: f32 = 0.55;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Modo {
    /// o curso da saída e o sorteio
    Curso,
    /// três pares de ângulos
    Pares,
    /// duas manivelas, dois motores
    Cinco,
}

/// O mecanismo em vista, com tudo o que o painel mostra dele.
#[derive(Clone)]
struct Vista {
    /// mm; quatro medidas ou cinco
    barras: Vec<f64>,
    /// rad e mm; zero no plano
    torcao: f64,
    s2: f64,
    s4: f64,
    ramo: bool,
    volta: Volta,
    /// posições da volta; vazia no de cinco barras
    curva: Vec<Posicao>,
    /// curso da saída (graus) com as barras fora de medida
    fabricado: Medida,
}

impl Vista {
    fn nova(barras: Vec<f64>, torcao: f64, s2: f64, s4: f64, ramo: bool, tol: f64) -> Vista {
        let mut v = Vista { barras, torcao, s2, s4, ramo, volta: Volta::default(), curva: vec![], fabricado: Medida::default() };
        v.conferir(tol);
        v
    }
    fn quatro(&self) -> Option<Quatro> {
        let l: [f64; 4] = self.barras.clone().try_into().ok()?;
        Some(Quatro::espacial(l, self.torcao, self.s2, self.s4))
    }
    fn cinco(&self) -> Option<Cinco> {
        self.barras.clone().try_into().ok().map(Cinco)
    }
    fn plano(&self) -> bool {
        self.torcao == 0. && self.s2 == self.s4
    }
    fn conferir(&mut self, tol: f64) {
        if let (Some(q), Ok(l)) = (self.quatro(), <[f64; 4]>::try_from(self.barras.clone())) {
            self.volta = q.volta(self.ramo, 720);
            self.curva = q.curva(self.ramo, POSICOES).into_iter().flatten().collect();
            self.fabricado = barras4_pecas::curso_fabricado(l, self.torcao, self.s2, self.s4, self.ramo, tol, 200, 1);
        } else if let Some(c) = self.cinco() {
            self.volta = Volta { fecha: c.alcance(36), ..Default::default() };
        }
    }
    fn fecha(&self) -> bool {
        self.volta.fecha > 0.
    }
}

type Sorteado = (Pedido, f64, Estatistica);

pub struct Estado {
    modo: Modo,
    usar_curso: bool,
    curso: f64,
    usar_tempo: bool,
    razao_tempo: f64,
    /// graus
    transmissao: f64,
    /// mm
    base: f64,
    /// graus e mm
    torcao: f64,
    s2: f64,
    s4: f64,
    quantidade: usize,
    tolerancia: f64,
    /// entrada e saída em graus
    pares: [[f64; 2]; 3],
    fio: Option<std::thread::JoinHandle<Sorteado>>,
    sorteado: Option<Sorteado>,
    escolhida: Option<usize>,
    vista: Option<Vista>,
    secao: Medidas,
    /// a pessoa mexeu na seção: medida nova não a troca
    secao_fixa: bool,
    /// giro da manivela (graus) e quanto a segunda gira para cada volta da primeira
    angulo: f64,
    segunda: f64,
    tocando: bool,
    enquadrar: bool,
    erro: Option<String>,
}

impl Default for Estado {
    fn default() -> Self {
        Estado {
            modo: Modo::Curso,
            usar_curso: true,
            curso: 60.,
            usar_tempo: false,
            razao_tempo: 1.2,
            transmissao: 40.,
            base: 100.,
            torcao: 0.,
            s2: 0.,
            s4: 0.,
            quantidade: 4000,
            tolerancia: 0.1,
            pares: [[40., 90.], [75., 105.], [110., 130.]],
            fio: None,
            sorteado: None,
            escolhida: None,
            vista: None,
            secao: Medidas::para(&[40., 120., 80., 100.]),
            secao_fixa: false,
            angulo: 0.,
            segunda: -0.5,
            tocando: true,
            enquadrar: false,
            erro: None,
        }
    }
}

pub fn abrir(st: &mut AsmState) {
    let mut est = st.barras4.take().unwrap_or_default();
    if est.vista.is_none() && est.fio.is_none() {
        sortear(&mut est);
    }
    st.barras4 = Some(est);
    st.fantasma_novo = true;
}

pub fn fechar(st: &mut AsmState) {
    st.barras4 = None;
    st.fantasma_novo = true;
}

fn sortear(est: &mut Estado) {
    let base = est.base;
    let p = Pedido {
        curso: est.usar_curso.then(|| est.curso.to_radians()),
        razao_tempo: est.usar_tempo.then_some(est.razao_tempo),
        transmissao: est.transmissao.to_radians(),
        torcao: est.torcao.to_radians(),
        s2: est.s2 / base,
        s4: est.s4 / base,
        ..Default::default()
    };
    let n = est.quantidade;
    est.erro = None;
    est.fio = Some(std::thread::spawn(move || (p, base, barras4::sortear(&p, n, PROPOSTAS, 1))));
}

/// Medidas de oficina: centésimo de milímetro.
fn centesimo(x: f64) -> f64 {
    (x * 100.).round() / 100.
}

fn mostrar(est: &mut Estado, v: Vista) {
    if !est.secao_fixa {
        let (material, em_pe) = (est.secao.material.clone(), est.secao.em_pe);
        est.secao = Medidas { material, em_pe, ..Medidas::para(&v.barras) };
    }
    est.erro = (!v.fecha()).then(|| "com essas medidas as barras não se alcançam em posição nenhuma".into());
    est.vista = Some(v);
    est.enquadrar = true;
}

fn escolher(est: &mut Estado, i: usize) {
    let Some((p, base, e)) = &est.sorteado else { return };
    let Some(c) = e.propostas.get(i) else { return };
    let l = [c.barras[0], c.barras[1], c.barras[2], 1.].map(|x| centesimo(x * base));
    let v = Vista::nova(l.to_vec(), p.torcao, p.s2 * base, p.s4 * base, c.ramo, est.tolerancia);
    est.escolhida = Some(i);
    mostrar(est, v);
}

fn receber(est: &mut Estado) {
    let Some(f) = est.fio.take_if(|f| f.is_finished()) else { return };
    match f.join() {
        Ok(r) => {
            let vazio = r.2.propostas.is_empty();
            est.sorteado = Some(r);
            if vazio {
                (est.vista, est.escolhida) = (None, None);
                est.erro = Some("nenhum mecanismo sorteado dá a volta: aumente a quantidade ou aproxime os eixos".into());
            } else if est.modo == Modo::Curso {
                escolher(est, 0);
            }
        }
        Err(_) => est.erro = Some("a conta parou por um erro interno".into()),
    }
}

/// Troca o modo e já mostra um mecanismo dele.
fn trocar_modo(est: &mut Estado, m: Modo) {
    est.modo = m;
    est.vista = None;
    est.escolhida = None;
    est.erro = None;
    match m {
        Modo::Curso if est.sorteado.is_some() => escolher(est, 0),
        Modo::Curso => sortear(est),
        Modo::Pares => por_pares(est),
        Modo::Cinco => {
            let v = Vista::nova([0.4, 1., 1., 0.4, 1.].map(|x| centesimo(x * est.base)).to_vec(), 0., 0., 0., true, est.tolerancia);
            mostrar(est, v);
        }
    }
}

fn por_pares(est: &mut Estado) {
    let g = |k: usize| [0, 1, 2].map(|i| est.pares[i][k].to_radians());
    match barras4::por_tres_posicoes(g(0), g(1), est.base) {
        // sem arredondar: é o que faz passar exato pelos três ângulos
        Some((l, ramo)) => {
            let v = Vista::nova(l.to_vec(), 0., 0., 0., ramo, est.tolerancia);
            mostrar(est, v);
        }
        None => {
            est.vista = None;
            est.erro = Some("nenhum conjunto de barras passa por esses três pares do mesmo lado: aproxime os ângulos de saída, ou some um mesmo valor a todos eles".into());
        }
    }
}

enum Acao {
    Fechar,
    Criar,
}

fn pedido_ui(ui: &mut egui::Ui, est: &mut Estado) {
    section(ui, "O que você quer");
    let mut novo = None;
    ui.horizontal_wrapped(|ui| {
        for (m, t, d) in [
            (Modo::Curso, tr("Curso da saída"), tr("Diga quanto a saída balança. O programa sorteia proporções e mostra as que chegam mais perto.")),
            (Modo::Pares, tr("Três posições"), tr("Diga em que ângulo a saída precisa estar para três ângulos da entrada. As medidas saem exatas.")),
            (Modo::Cinco, tr("Cinco barras"), tr("Duas manivelas com dois motores: a ponta do meio vai aonde os dois mandarem.")),
        ] {
            if ui.selectable_label(est.modo == m, t).on_hover_text(d).clicked() && est.modo != m {
                novo = Some(m);
            }
        }
    });
    if let Some(m) = novo {
        trocar_modo(est, m);
    }
    ui.add(dv(&mut est.base).speed(1.).range(5.0..=10_000.0).suffix(" mm").rotulo(tr("Distância entre os eixos fixos")).dica(tr("A base: do eixo do motor ao eixo da saída. As outras barras saem em proporção a ela.")));
    match est.modo {
        Modo::Curso => {
            espaco_ui(ui, est);
            ui.horizontal(|ui| {
                ui.checkbox(&mut est.usar_curso, tr("Ângulo que a saída percorre")).on_hover_text(tr("Desligado, qualquer ângulo serve e vence a melhor transmissão."));
                ui.add_enabled(est.usar_curso, dv(&mut est.curso).speed(0.5).range(1.0..=360.0).suffix("°").dica(tr("De um extremo ao outro da saída. 360 pede que ela também dê a volta.")));
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut est.usar_tempo, tr("Ida mais lenta que a volta")).on_hover_text(tr("Retorno rápido: com o motor em velocidade constante, um sentido demora mais que o outro."));
                ui.add_enabled(est.usar_tempo, dv(&mut est.razao_tempo).speed(0.01).range(1.0..=5.0).suffix("×").dica(tr("Tempo da ida dividido pelo da volta. 1 é igual.")));
            });
            ui.add(dv(&mut est.transmissao).speed(0.5).range(0.0..=85.0).suffix("°").rotulo(tr("Menor ângulo de transmissão")).dica(tr("Quanto a biela empurra de lado, e não na direção do pino. Perto de 90° é o melhor; abaixo de 40° a força nos pinos cresce muito.")));
            egui::CollapsingHeader::new(tr("Sorteio")).id_salt("barras4_mais").show(ui, |ui| {
                ui.add(dv(&mut est.quantidade).speed(50.).range(100..=100_000).rotulo(tr("Mecanismos sorteados")).dica(tr("Mais sorteios, estatística mais firme e conta mais longa.")));
            });
            ui.horizontal(|ui| {
                if est.fio.is_some() {
                    ui.spinner();
                    ui.label(tr("Sorteando…"));
                } else if ui.button(RichText::new(tr("Procurar mecanismos")).strong()).clicked() {
                    sortear(est);
                }
            });
        }
        Modo::Pares => {
            for (i, p) in est.pares.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(format!("{}.", i + 1));
                    ui.add(dv(&mut p[0]).speed(0.5).range(-360.0..=360.0).suffix("°").rotulo(tr("Ângulo da entrada")).dica(tr("Ângulo da manivela, medido da linha entre os dois eixos.")));
                    ui.add(dv(&mut p[1]).speed(0.5).range(-360.0..=360.0).suffix("°").rotulo(tr("Ângulo da saída")).dica(tr("Ângulo do balancim, medido da mesma linha.")));
                });
            }
            if ui.button(RichText::new(tr("Achar as barras")).strong()).clicked() {
                por_pares(est);
            }
        }
        Modo::Cinco => {
            ui.add(dv(&mut est.segunda).speed(0.05).range(-5.0..=5.0).suffix("×").rotulo(tr("Giro da segunda manivela")).dica(tr("Só na prévia: quantas voltas a segunda dá para cada volta da primeira. Negativo gira ao contrário.")));
        }
    }
    if let Some(e) = &est.erro {
        ui.label(RichText::new(crate::i18n::tr_msg(e).to_string()).color(crate::theme::st_err()));
    }
}

/// Num plano só, ou com os eixos em direções diferentes e a biela presa por olhais, que giram e inclinam.
fn espaco_ui(ui: &mut egui::Ui, est: &mut Estado) {
    let plano = est.torcao == 0. && est.s2 == est.s4;
    ui.horizontal_wrapped(|ui| {
        if ui.selectable_label(plano, tr("Num plano")).on_hover_text(tr("Os dois eixos paralelos e pinos comuns: as barras andam em planos paralelos.")).clicked() && !plano {
            (est.torcao, est.s2, est.s4) = (0., 0., 0.);
        }
        if ui.selectable_label(!plano, tr("Com olhais, fora do plano")).on_hover_text(tr("Os eixos apontam para lados diferentes e a biela tem um olhal com esfera em cada ponta, como num braço de suspensão.")).clicked() && plano {
            (est.torcao, est.s2, est.s4) = (90., (0.2 * est.base).round(), (0.4 * est.base).round());
        }
    });
    if !plano {
        ui.add(dv(&mut est.torcao).speed(1.).range(-180.0..=180.0).suffix("°").rotulo(tr("Ângulo entre os eixos")).dica(tr("Zero é o mecanismo plano. Com 90° a saída balança num plano atravessado ao do motor.")));
        ui.add(dv(&mut est.s2).speed(1.).range(-10_000.0..=10_000.0).suffix(" mm").rotulo(tr("Avanço da manivela no eixo")).dica(tr("Quanto a manivela fica deslocada ao longo do eixo do motor.")));
        ui.add(dv(&mut est.s4).speed(1.).range(-10_000.0..=10_000.0).suffix(" mm").rotulo(tr("Avanço da saída no eixo")).dica(tr("Quanto o balancim fica deslocado ao longo do eixo dele.")));
    }
}

fn pct(n: usize, de: usize) -> String {
    format!("{:.0}%", 100. * n as f64 / de.max(1) as f64)
}

fn largura_util(ui: &egui::Ui) -> f32 {
    ui.available_width().min(ui.clip_rect().right() - ui.cursor().left() - 10.).max(160.)
}

/// Quantos mecanismos dão cada curso, de 15 em 15 graus; a faixa do curso pedido vem na cor de destaque.
fn histograma(ui: &mut egui::Ui, h: &[usize; 12], pedido: Option<f64>) {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(largura_util(ui), 96.), egui::Sense::hover());
    let p = ui.painter_at(r);
    let vis = ui.visuals();
    p.rect_filled(r, 4., vis.extreme_bg_color);
    let area = Rect::from_min_max(r.min + egui::vec2(10., 8.), r.max - egui::vec2(10., 18.));
    let passo = area.width() / h.len() as f32;
    let maior = h.iter().copied().max().unwrap_or(0).max(1) as f32;
    let alvo = pedido.map(|g| ((g / 15.) as usize).min(h.len() - 1));
    for (i, n) in h.iter().enumerate() {
        let x = area.left() + i as f32 * passo;
        let alt = (*n as f32 / maior * area.height()).max(if *n > 0 { 1.5 } else { 0. });
        let cor = if alvo == Some(i) { crate::theme::accent(vis) } else { vis.weak_text_color() };
        p.rect_filled(Rect::from_min_max(egui::pos2(x + 1., area.bottom() - alt), egui::pos2(x + passo - 1., area.bottom())), 2., cor);
    }
    let fonte = egui::FontId::proportional(11.);
    for g in [0, 45, 90, 135, 180] {
        let x = area.left() + g as f32 / 180. * area.width();
        let lado = if g == 0 { egui::Align2::LEFT_TOP } else if g == 180 { egui::Align2::RIGHT_TOP } else { egui::Align2::CENTER_TOP };
        p.text(egui::pos2(x, area.bottom() + 3.), lado, format!("{g}°"), fonte.clone(), vis.weak_text_color());
    }
    if let Some(q) = resp.hover_pos().filter(|q| area.x_range().contains(q.x)) {
        let i = (((q.x - area.left()) / passo) as usize).min(h.len() - 1);
        resp.on_hover_text(format!("{} {}° {} {}°: {} {}", tr("Curso de"), i * 15, tr("até"), (i + 1) * 15, h[i], tr("mecanismos")));
    }
}

/// Uma casa decimal, no jeito de escrever da interface.
fn dec(v: f64) -> String {
    fmt((v * 10.).round() / 10.)
}

fn estatistica_ui(ui: &mut egui::Ui, est: &mut Estado) {
    let Some((p, base, e)) = &est.sorteado else { return };
    section(ui, "Estatística");
    let n = e.sorteadas;
    ui.label(RichText::new(format!("{n} {} · {} {} · {} {} · {} {}", tr("sorteados"), pct(e.fecham, n), tr("montam"), pct(e.inteiras, n), tr("dão a volta inteira"), pct(e.boas, n), tr("também transmitem bem"))).small());
    if e.inteiras > 0 {
        ui.label(RichText::new(tr("Curso das saídas que vão e voltam")).small());
        histograma(ui, &e.histograma, p.curso.map(f64::to_degrees));
        ui.label(RichText::new(format!("{} {}° ± {}°", tr("média"), fmt(e.curso.media.round()), fmt(e.curso.desvio.round()))).weak().small());
    }
    if p.torcao == 0. && p.s2 == p.s4 {
        egui::CollapsingHeader::new(tr("Tipos que saíram")).id_salt("barras4_tipos").show(ui, |ui| {
            for (c, k) in &e.classes {
                ui.label(RichText::new(format!("{}: {}", tr(c.nome()), pct(*k, n))).small()).on_hover_text(tr(explica(*c)));
            }
        });
    }
    section(ui, "Propostas");
    let mut quer = None;
    egui::Grid::new("barras4_propostas").num_columns(4).striped(true).spacing([10., 4.]).show(ui, |ui| {
        for (t, d) in [
            (tr("Medidas (mm)"), tr("Manivela, acoplador, balancim e base.")),
            (tr("Percurso"), tr("Ângulo que a saída percorre.")),
            (tr("Transm."), tr("Menor ângulo de transmissão da volta.")),
            (tr("Ida/volta"), tr("Tempo da ida dividido pelo da volta.")),
        ] {
            ui.label(RichText::new(t).weak().small()).on_hover_text(d);
        }
        ui.end_row();
        for (i, c) in e.propostas.iter().enumerate() {
            let l = [c.barras[0], c.barras[1], c.barras[2], 1.].map(|x| format!("{:.0}", x * base)).join(" · ");
            if ui.selectable_label(est.escolhida == Some(i), l).on_hover_text(tr("Mostrar este mecanismo no 3D")).clicked() {
                quer = Some(i);
            }
            ui.label(format!("{:.0}°", c.volta.curso.to_degrees()));
            ui.label(format!("{:.0}°", c.volta.transmissao_min.to_degrees()));
            ui.label(fmt((c.volta.razao_tempo * 100.).round() / 100.));
            ui.end_row();
        }
    });
    if let Some(i) = quer {
        escolher(est, i);
    }
}

fn explica(c: Classe) -> &'static str {
    match c {
        Classe::ManivelaBalancim => "A manivela dá a volta e a saída vai e volta. É o mais usado com motor.",
        Classe::BalancimManivela => "A volta inteira é do lado da saída: serve para pedal e alavanca que giram um eixo.",
        Classe::DuplaManivela => "As duas dão a volta, com a saída ora mais rápida, ora mais lenta.",
        Classe::DuploBalancim => "Entrada e saída só balançam; quem dá a volta é a barra do meio.",
        Classe::TriploBalancim => "Nenhuma barra dá a volta: só serve para movimento limitado.",
        Classe::PontoDeMudanca => "As barras podem ficar todas em linha, e ali o sentido não é certo. Evite.",
    }
}

fn medidas_ui(ui: &mut egui::Ui, est: &mut Estado) {
    let Some(mut v) = est.vista.clone() else { return };
    section(ui, "Medidas do mecanismo");
    let nomes = if v.barras.len() == 5 {
        vec![tr("Manivela 1"), tr("Barra 1"), tr("Barra 2"), tr("Manivela 2"), tr("Base")]
    } else {
        vec![tr("Manivela"), tr("Acoplador"), tr("Balancim"), tr("Base")]
    };
    let mut mudou = false;
    for (nome, x) in nomes.iter().zip(v.barras.iter_mut()) {
        mudou |= ui.add(dv(x).speed(0.5).range(1.0..=100_000.0).suffix(" mm").rotulo(*nome).dica(tr("Distância entre os centros dos dois furos. A prévia muda na hora."))).changed();
    }
    mudou |= ui.checkbox(&mut v.ramo, tr("Montar do outro lado")).on_hover_text(tr("As mesmas barras montam de dois jeitos, um espelho do outro.")).changed();
    let antes = est.tolerancia;
    if v.barras.len() == 4 {
        ui.add(dv(&mut est.tolerancia).speed(0.01).range(0.0..=5.0).suffix(" mm").rotulo(tr("Erro de fabricação")).dica(tr("Quanto cada barra pode sair maior ou menor. O programa sorteia 200 mecanismos assim e mede o curso de cada um.")));
    }
    if mudou || est.tolerancia != antes {
        v.conferir(est.tolerancia);
        let enquadrar = est.enquadrar;
        est.escolhida = if mudou { None } else { est.escolhida };
        mostrar(est, v.clone());
        est.enquadrar = enquadrar;
    }
    let linha = |ui: &mut egui::Ui, t: String| ui.label(RichText::new(t).small());
    if !v.fecha() {
        return;
    }
    if v.barras.len() == 5 {
        linha(ui, format!("{} {:.0}% {}", tr("Fecha em"), v.volta.fecha * 100., tr("das combinações das duas manivelas")));
        return;
    }
    if v.plano() {
        if let Ok(l) = <[f64; 4]>::try_from(v.barras.clone()) {
            let c = barras4::classe(l);
            linha(ui, tr(c.nome()).to_string()).on_hover_text(tr(explica(c)));
        }
    }
    linha(ui, format!("{} {}° ({} {}° {} {}°)", tr("Curso da saída"), dec(v.volta.curso.to_degrees()), tr("fabricado: de"), dec(v.fabricado.min), tr("até"), dec(v.fabricado.max)));
    if !v.volta.inteira {
        ui.label(RichText::new(format!("{} {:.0}% {}", tr("A manivela não dá a volta: monta em"), v.volta.fecha * 100., tr("das posições"))).small().color(crate::theme::st_warn()));
    }
    if v.volta.transmissao_min < est.transmissao.to_radians() - 1e-6 {
        ui.label(RichText::new(format!("{} {:.0}°: {}", tr("Transmissão mínima de"), v.volta.transmissao_min.to_degrees(), tr("a força nos pinos cresce ali"))).small().color(crate::theme::st_warn()));
    }
}

/// Uma grandeza ao longo da volta da entrada, com o cursor na posição mostrada.
fn curva_ui(ui: &mut egui::Ui, titulo: &str, unidade: &str, pts: &[(f64, f64)], x: f64, cor: Color32) {
    let aqui = pts.iter().min_by(|a, b| (a.0 - x).abs().total_cmp(&(b.0 - x).abs())).map(|p| p.1);
    ui.label(RichText::new(format!("{titulo}{}", aqui.map(|v| format!(": {}{unidade}", fmt((v * 100.).round() / 100.))).unwrap_or_default())).small());
    let (r, _) = ui.allocate_exact_size(egui::vec2(largura_util(ui), 84.), egui::Sense::hover());
    let p = ui.painter_at(r);
    let vis = ui.visuals();
    p.rect_filled(r, 4., vis.extreme_bg_color);
    let fonte = egui::FontId::proportional(11.);
    let fraco = vis.weak_text_color();
    let grade = egui::Stroke::new(0.5, vis.widgets.noninteractive.bg_stroke.color);
    let area = Rect::from_min_max(r.min + egui::vec2(42., 8.), r.max - egui::vec2(12., 18.));
    let (lo, hi) = pts.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
    let (lo, hi) = if hi - lo < 1e-6 { (lo - 1., hi + 1.) } else { (lo, hi) };
    let em = |x: f64, y: f64| egui::pos2(area.left() + (x / 360.) as f32 * area.width(), area.bottom() - ((y - lo) / (hi - lo)) as f32 * area.height());
    for y in crate::asm_estudo::marcas(lo, hi, 3).into_iter().filter(|y| (lo..=hi).contains(y)) {
        let a = em(0., y);
        p.line_segment([a, egui::pos2(area.right(), a.y)], grade);
        p.text(egui::pos2(area.left() - 4., a.y), egui::Align2::RIGHT_CENTER, fmt(y), fonte.clone(), fraco);
    }
    for g in [0., 90., 180., 270., 360.] {
        let a = em(g, lo);
        p.line_segment([egui::pos2(a.x, area.top()), a], grade);
        p.text(egui::pos2(a.x, area.bottom() + 3.), egui::Align2::CENTER_TOP, format!("{g:.0}°"), fonte.clone(), fraco);
    }
    // onde o mecanismo não fecha não há traço
    let salto = 360. / POSICOES as f64 * 1.5;
    for t in pts.chunk_by(|a, b| b.0 - a.0 < salto) {
        p.add(egui::Shape::line(t.iter().map(|q| em(q.0, q.1)).collect(), egui::Stroke::new(1.8, cor)));
    }
    let a = em(x, lo);
    p.line_segment([egui::pos2(a.x, area.top()), a], egui::Stroke::new(1., vis.text_color()));
    if let Some(v) = aqui {
        p.circle_filled(em(x, v), 3., cor);
    }
}

fn movimento_ui(ui: &mut egui::Ui, est: &mut Estado) {
    let Some(v) = est.vista.as_ref().filter(|v| v.fecha()) else { return };
    section(ui, "Movimento");
    ui.horizontal(|ui| {
        if ui.button(if est.tocando { tr("Parar") } else { tr("Tocar") }).clicked() {
            est.tocando = !est.tocando;
        }
        if ui.add(crate::ui_ext::slider(&mut est.angulo, 0.0..=360.0).suffix("°")).on_hover_text(tr("Ângulo da manivela. Arraste para levar a prévia a uma posição.")).changed() {
            est.tocando = false;
        }
    });
    if v.curva.is_empty() {
        return;
    }
    let cor = crate::theme::accent(ui.visuals());
    let x = est.angulo;
    // a saída pode dar a volta: desenrola para o traço não saltar
    let mut soma = 0.;
    let mut antes: Option<f64> = None;
    let saida: Vec<(f64, f64)> = v
        .curva
        .iter()
        .map(|p| {
            let g = p.saida.to_degrees();
            soma += antes.map_or(g, |a| (g - a + 540.).rem_euclid(360.) - 180.);
            antes = Some(g);
            (p.entrada.to_degrees(), soma)
        })
        .collect();
    let de = |f: &dyn Fn(&Posicao) -> f64| v.curva.iter().map(|p| (p.entrada.to_degrees(), f(p))).collect::<Vec<_>>();
    curva_ui(ui, tr("Ângulo da saída"), "°", &saida, x, cor);
    curva_ui(ui, tr("Velocidade da saída para 1 da entrada"), "", &de(&|p| p.razao), x, cor);
    curva_ui(ui, tr("Ângulo de transmissão"), "°", &de(&|p| p.transmissao.to_degrees()), x, cor);
    ui.label(RichText::new(tr("Sem atrito, o torque da saída é o do motor dividido por essa velocidade: onde ela é pequena, a saída sai forte.")).weak().small());
}

fn pecas_ui(ui: &mut egui::Ui, est: &mut Estado, acao: &mut Option<Acao>) {
    if est.vista.is_none() {
        return;
    }
    section(ui, "Peças");
    let s = &mut est.secao;
    let mut fixa = false;
    fixa |= ui.add(dv(&mut s.largura).speed(0.5).range(2.0..=2000.0).suffix(" mm").rotulo(tr("Largura")).dica(tr("Largura da barra e diâmetro do olhal na ponta."))).changed();
    fixa |= ui.add(dv(&mut s.espessura).speed(0.5).range(0.5..=1000.0).suffix(" mm").rotulo(tr("Espessura")).dica(tr("Cada barra fica numa camada com esta espessura, para nenhuma bater na outra."))).changed();
    fixa |= ui.add(dv(&mut s.pino).speed(0.5).range(0.5..=1000.0).suffix(" mm").rotulo(tr("Diâmetro do pino")).dica(tr("O furo do olhal é este diâmetro mais a folga."))).changed();
    ui.add(dv(&mut s.folga).speed(0.01).range(0.0..=5.0).suffix(" mm").rotulo(tr("Folga do furo")).dica(tr("Diferença entre o diâmetro do furo e o do pino.")));
    est.secao_fixa |= fixa;
    ui.horizontal(|ui| {
        ui.label(tr("Material"));
        egui::ComboBox::from_id_salt("barras4_material").selected_text(s.material.clone()).show_ui(ui, |ui| {
            for m in fenkra_core::materiais::MATERIAIS {
                ui.selectable_value(&mut s.material, m.nome.to_string(), m.nome);
            }
        });
    })
    .response
    .on_hover_text(tr("Dá a massa das peças na simulação com peso e forças."));
    ui.checkbox(&mut s.em_pe, tr("Mecanismo em pé")).on_hover_text(tr("Ligado, o peso das peças age no plano do movimento. Desligado, ele fica deitado, como numa mesa."));
    if ui.button(RichText::new(tr("Criar as peças")).strong()).on_hover_text(tr("Põe na montagem as barras com olhais, os pinos, a base e as juntas. Cada barra é uma peça com parâmetros.")).clicked() {
        *acao = Some(Acao::Criar);
    }
    ui.label(RichText::new(tr("Os pinos saem lisos: escolha a trava, como anel ou contrapino, antes de fabricar.")).weak().small());
}

/// Começo de nome de arquivo que ninguém usa na pasta nem nas peças que esperam o Salvar.
fn prefixo_livre(st: &AsmState, dir: &std::path::Path) -> String {
    (1..)
        .map(|i| if i == 1 { "barras_".to_string() } else { format!("barras{i}_") })
        .find(|p| {
            let f = dir.join(format!("{p}base.fkp"));
            !f.exists() && !st.cache.e_pendente(&f)
        })
        .unwrap_or_default()
}

/// Cria as peças na memória (os arquivos nascem no Salvar) e o mecanismo na montagem, num desfazer só.
/// Devolve a junta do motor.
fn criar(st: &mut AsmState, est: &Estado, dir: &std::path::Path) -> Result<Id, String> {
    let v = est.vista.as_ref().ok_or("escolha um mecanismo")?;
    let nome = if v.barras.len() == 5 { tr("Cinco barras") } else { tr("Quatro barras") };
    let r = Receita {
        nome: nome.into(),
        barras: v.barras.clone(),
        torcao: v.torcao,
        s2: v.s2,
        s4: v.s4,
        ramo: v.ramo,
        inicio: [None; 2],
        medidas: est.secao.clone(),
        prefixo: prefixo_livre(st, dir),
    };
    let f = barras4_pecas::criar(&r)?;
    let caminhos: Vec<(PathBuf, String)> = f.pecas.iter().map(|(a, _)| dir.join(a)).map(|p| (p.clone(), st.rel_path(&p))).collect();
    st.push_undo();
    for ((p, _), (_, d)) in caminhos.iter().zip(&f.pecas) {
        st.cache.definir_pendente(p, d.clone());
    }
    let (_, juntas) = barras4_pecas::inserir(&mut st.asm, &f, |a| f.pecas.iter().position(|x| x.0 == a).map_or_else(|| a.to_string(), |i| caminhos[i].1.clone()));
    st.solve();
    st.modified = true;
    let motor = juntas.first().ok_or("o mecanismo saiu sem juntas")?.1;
    st.sel = Some(motor);
    Ok(motor)
}

/// Painel livre, aberto até a pessoa concluir.
pub fn painel(app: &mut App, ctx: &egui::Context, area: Rect) {
    if app.settings.bench != crate::settings::Bench::Montagem {
        return;
    }
    let Some(st) = app.asm.as_mut() else { return };
    let Some(mut est) = st.barras4.take() else { return };
    receber(&mut est);
    let (dt, focado) = ctx.input(|i| (f64::from(i.stable_dt.min(0.1)), i.focused));
    if est.tocando && est.vista.as_ref().is_some_and(Vista::fecha) {
        est.angulo = (est.angulo + 60. * dt).rem_euclid(360.);
        st.fantasma_novo = true;
        // com a janela de fundo, um quadro de vez em quando basta
        ctx.request_repaint_after(std::time::Duration::from_millis(if focado { 16 } else { 250 }));
    } else if est.fio.is_some() {
        ctx.request_repaint_after(std::time::Duration::from_millis(60));
    }
    let cfg = Painel { nome: PAINEL.into(), titulo: tr("Mecanismo de barras").to_string(), padrao: paineis::abaixo_do_cubo(area, 360.), largura: 360., redimensiona: true };
    let posicao = app.settings.painel(PAINEL, Encaixe::Direita);
    let mut acao = None;
    let antes = est.angulo;
    let saida = paineis::mostrar(ctx, area, &cfg, posicao, |ui| {
        if crate::app::done_bar(ui) {
            acao = Some(Acao::Fechar);
        }
        egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
            pedido_ui(ui, &mut est);
            if est.modo == Modo::Curso {
                estatistica_ui(ui, &mut est);
            }
            medidas_ui(ui, &mut est);
            movimento_ui(ui, &mut est);
            pecas_ui(ui, &mut est, &mut acao);
        });
    });
    if let Some(p) = saida.movido {
        app.settings.guardar_painel(PAINEL, p);
    }
    let ocupada = app.enquadrando();
    let Some(st) = app.asm.as_mut() else { return };
    let mut caixa = None;
    if est.enquadrar && !ocupada {
        est.enquadrar = false;
        caixa = caixa_da_vista(&est);
        st.fantasma_novo = true;
    }
    if est.angulo != antes {
        st.fantasma_novo = true;
    }
    let mut aviso = None;
    match acao {
        Some(Acao::Fechar) => {
            fechar(st);
            return;
        }
        Some(Acao::Criar) => {
            // sem arquivo a montagem não tem pasta: a pessoa diz onde as peças vão ficar
            let dir = st.dir().or_else(|| crate::dialogo_dono::novo().set_title(tr("Pasta das peças do mecanismo")).pick_folder());
            if let Some(dir) = dir {
                match criar(st, &est, &dir) {
                    Ok(_) => {
                        fechar(st);
                        app.toast(tr("Mecanismo criado. Use Simular para dar o movimento do motor, a carga e o atrito; os arquivos das peças nascem ao salvar."), false);
                        app.fit_now();
                        return;
                    }
                    Err(e) => aviso = Some(crate::i18n::tr_msg(&e).to_string()),
                }
            }
        }
        None => {}
    }
    st.barras4 = Some(est);
    if let Some(b) = caixa {
        app.enquadrar_caixa(b);
    }
    if let Some(t) = aviso {
        app.toast(t, true);
    }
}

/// Uma barra da prévia: pontas, eixo do furo e quanto anda nele (a camada).
struct Barra {
    p: V3,
    q: V3,
    eixo: V3,
    camada: f64,
    /// a base e o que está parado ficam na cor fraca
    fixa: bool,
}

/// As barras com a manivela em `graus`; vazio onde o mecanismo não fecha.
fn barras_em(v: &Vista, m: &Medidas, graus: f64, segunda: f64) -> Vec<Barra> {
    const Z: V3 = [0., 0., 1.];
    let a = graus.to_radians();
    let na = |i: usize| barras4_pecas::camada(m, i);
    if let Some(c) = v.cinco() {
        let l = c.0;
        // a segunda parte do lado oposto: as duas começam abertas
        let b = std::f64::consts::PI + a * segunda;
        let Some(t) = c.ponta(a, b, v.ramo) else { return vec![] };
        let (p, q, t) = ([l[0] * a.cos(), l[0] * a.sin(), 0.], [l[4] + l[3] * b.cos(), l[3] * b.sin(), 0.], [t[0], t[1], 0.]);
        let d = [l[4], 0., 0.];
        return [([0.; 3], d, true), ([0.; 3], p, false), (p, t, false), (q, t, false), (d, q, false)].into_iter().enumerate().map(|(i, (p, q, fixa))| Barra { p, q, eixo: Z, camada: na(i), fixa }).collect();
    }
    let Some(q) = v.quatro() else { return vec![] };
    let Some(x) = q.em(a, v.ramo) else { return vec![] };
    let (o, d) = (q.entrada.centro, q.saida.centro);
    if v.plano() {
        return [(o, d, true), (o, x.a, false), (x.a, x.b, false), (d, x.b, false)].into_iter().enumerate().map(|(i, (p, q, fixa))| Barra { p, q, eixo: Z, camada: na(i), fixa }).collect();
    }
    let livre = |p: V3, q: V3| barras4::de_lado(unit(sub(q, p)));
    vec![
        Barra { p: o, q: d, eixo: livre(o, d), camada: 0., fixa: true },
        Barra { p: o, q: x.a, eixo: q.entrada.eixo, camada: 0., fixa: false },
        Barra { p: x.a, q: x.b, eixo: livre(x.a, x.b), camada: 0., fixa: false },
        Barra { p: d, q: x.b, eixo: q.saida.eixo, camada: 0., fixa: false },
    ]
}

/// Chapa com as pontas redondas, em triângulos soltos.
fn chapa(dst: &mut Vec<MeshVertex>, b: &Barra, m: &Medidas, no_mundo: &fenkra_montagem::Placement, col: [f32; 4]) {
    let (w, d) = (unit(b.eixo), sub(b.q, b.p));
    if norm(d) < 1e-6 {
        return;
    }
    let u = unit(d);
    let v = cross(w, u);
    let (r, h) = (m.largura / 2., m.espessura / 2.);
    let n = 12;
    // contorno no sentido anti-horário visto da ponta do eixo: meia volta em q e meia em p
    let contorno: Vec<(V3, V3)> = (0..=n)
        .map(|i| (b.q, i))
        .chain((0..=n).map(|i| (b.p, i + n)))
        .map(|(c, i)| {
            let a = std::f64::consts::PI * (i as f64 / n as f64 - 0.5);
            let nr = [0, 1, 2].map(|k| u[k] * a.cos() + v[k] * a.sin());
            ([0, 1, 2].map(|k| c[k] + nr[k] * r + w[k] * b.camada), nr)
        })
        .collect();
    let lado = |p: V3, s: f64| [0, 1, 2].map(|k| p[k] + w[k] * h * s);
    let mut tri = |v: [(V3, V3); 3]| {
        for (p, nr) in v {
            let f = |x: V3| x.map(|c| c as f32);
            dst.push(MeshVertex { pos: f(no_mundo.point(p)), nrm: f(no_mundo.dir(nr)), col, mat: [1., 0., 1., 0.] });
        }
    };
    let k = contorno.len();
    let fundo = w.map(|x| -x);
    for i in 0..k {
        let ((p, np), (q, nq)) = (contorno[i], contorno[(i + 1) % k]);
        if i > 0 && i + 1 < k {
            let o = contorno[0].0;
            tri([(lado(o, 1.), w), (lado(p, 1.), w), (lado(q, 1.), w)]);
            tri([(lado(o, -1.), fundo), (lado(q, -1.), fundo), (lado(p, -1.), fundo)]);
        }
        tri([(lado(p, -1.), np), (lado(q, -1.), nq), (lado(q, 1.), nq)]);
        tri([(lado(p, -1.), np), (lado(q, 1.), nq), (lado(p, 1.), np)]);
    }
}

/// Esfera do olhal, em triângulos soltos.
fn esfera(dst: &mut Vec<MeshVertex>, c: V3, r: f64, no_mundo: &fenkra_montagem::Placement, col: [f32; 4]) {
    const N: usize = 10;
    let em = |i: usize, j: usize| {
        let (la, lo) = (std::f64::consts::PI * (i as f64 / N as f64 - 0.5), std::f64::consts::TAU * j as f64 / (2 * N) as f64);
        [la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin()]
    };
    for i in 0..N {
        for j in 0..2 * N {
            let (a, b, d, e) = (em(i, j), em(i, j + 1), em(i + 1, j + 1), em(i + 1, j));
            for n in [a, b, d, a, d, e] {
                let f = |x: V3| x.map(|c| c as f32);
                dst.push(MeshVertex { pos: f(no_mundo.point([0, 1, 2].map(|k| c[k] + r * n[k]))), nrm: f(no_mundo.dir(n)), col, mat: [1., 0., 1., 0.] });
            }
        }
    }
}

fn v3(p: V3) -> Vec3 {
    Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32)
}

/// O espaço que a prévia ocupa numa volta.
fn caixa_da_vista(est: &Estado) -> Option<(Vec3, Vec3)> {
    let v = est.vista.as_ref()?;
    let mundo = barras4_pecas::lugar(est.secao.em_pe);
    let pts: Vec<Vec3> = (0..24).flat_map(|i| barras_em(v, &est.secao, f64::from(i) * 15., est.segunda)).flat_map(|b| [b.p, b.q]).map(|p| v3(mundo.point(p))).collect();
    let margem = Vec3::splat(est.secao.largura as f32);
    let (a, b) = pts.iter().fold((*pts.first()?, *pts.first()?), |(a, b), p| (a.min(*p), b.max(*p)));
    Some((a - margem, b + margem))
}

/// O mecanismo em vista, translúcido, e o caminho do meio do acoplador (ou da ponta, com cinco barras).
pub fn na_cena(st: Option<&AsmState>, vis: &egui::Visuals, s: &mut Scene) {
    let Some(est) = st.and_then(|s| s.barras4.as_ref()) else { return };
    let Some(v) = est.vista.as_ref().filter(|v| v.fecha()) else { return };
    let mundo = barras4_pecas::lugar(est.secao.em_pe);
    let rgb = |c: Color32| [c.r(), c.g(), c.b()].map(|x| f32::from(x) / 255.);
    let (forte, fraca) = (rgb(crate::theme::accent(vis)), rgb(vis.weak_text_color()));
    let cinco = v.barras.len() == 5;
    let olhais = !cinco && !v.plano();
    // com olhais a biela é uma haste redonda, mais fina que as barras
    let haste = Medidas { largura: est.secao.pino, espessura: est.secao.pino, ..est.secao.clone() };
    for (i, b) in barras_em(v, &est.secao, est.angulo, est.segunda).into_iter().enumerate() {
        let [r, g, bl] = if b.fixa { fraca } else { forte };
        let biela = olhais && i == 2;
        chapa(&mut s.ghost, &b, if biela { &haste } else { &est.secao }, &mundo, [r, g, bl, ALFA]);
        if biela {
            let escura = [r, g, bl].map(|x| x * 0.55);
            for c in [b.p, b.q] {
                esfera(&mut s.ghost, c, 1.25 * est.secao.pino, &mundo, [escura[0], escura[1], escura[2], 0.9]);
            }
        }
    }
    // plano: a cabeça do pino marca onde duas barras se articulam
    if !olhais {
        for b in barras_em(v, &est.secao, est.angulo, est.segunda) {
            let [r, g, bl] = forte.map(|x| x * 0.55);
            for c in [b.p, b.q] {
                esfera(&mut s.ghost, [0, 1, 2].map(|k| c[k] + b.eixo[k] * b.camada), 0.55 * est.secao.pino.max(est.secao.espessura), &mundo, [r, g, bl, 0.9]);
            }
        }
    }
    // com cinco barras a figura só fecha depois de algumas voltas da primeira manivela
    let voltas = if cinco { 4 } else { 1 };
    let caminho: Vec<Option<V3>> = (0..=voltas * 120)
        .map(|i| {
            let l = barras_em(v, &est.secao, f64::from(i) * 3., est.segunda);
            let b = l.get(2)?;
            Some(mundo.point([0, 1, 2].map(|k| if cinco { b.q[k] } else { (b.p[k] + b.q[k]) / 2. } + b.eixo[k] * b.camada)))
        })
        .collect();
    let [r, g, b] = rgb(vis.text_color());
    for w in caminho.windows(2) {
        if let [Some(p), Some(q)] = w {
            s.overlay.extend([p, q].map(|p| LineVertex { pos: p.map(|x| x as f32), col: [r, g, b, 1.] }));
        }
    }
}

/// `FENKRA_DEMO_ASM=barras` / `barras_cruzado` / `barras_cinco`: o painel aberto com o mecanismo em vista.
pub fn demo(st: &mut AsmState, nome: &str) {
    // as placas do exemplo taparem o mecanismo não ajuda ninguém
    for n in st.asm.nodes.iter_mut().filter(|n| !matches!(n.kind, fenkra_montagem::NodeKind::Group)) {
        n.visible = false;
    }
    let mut est = Estado { tocando: false, angulo: 60., ..Default::default() };
    if nome == "barras_cinco" {
        trocar_modo(&mut est, Modo::Cinco);
    } else {
        if nome == "barras_cruzado" {
            (est.torcao, est.s2, est.s4) = (90., 20., 40.);
        }
        sortear(&mut est);
    }
    st.barras4 = Some(est);
    st.fantasma_novo = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn com(nome: &str) -> Estado {
        let mut st = AsmState::new(fenkra_montagem::Assembly::new("t"), None);
        demo(&mut st, nome);
        let mut est = st.barras4.take().unwrap();
        while est.fio.is_some() {
            std::thread::sleep(std::time::Duration::from_millis(5));
            receber(&mut est);
        }
        est
    }

    #[test]
    fn sorteio_mostra_a_primeira_proposta_e_ela_mexe() {
        for nome in ["barras", "barras_cruzado", "barras_cinco"] {
            let est = com(nome);
            let v = est.vista.as_ref().unwrap_or_else(|| panic!("{nome}: {:?}", est.erro));
            assert!(v.fecha() && est.erro.is_none(), "{nome}");
            let n = if nome == "barras_cinco" { 5 } else { 4 };
            let (a, b) = (barras_em(v, &est.secao, 30., -0.5), barras_em(v, &est.secao, 60., -0.5));
            assert_eq!((a.len(), b.len()), (n, n), "{nome}");
            assert!(norm(sub(a[1].q, b[1].q)) > 1., "{nome}");
            // o comprimento de cada barra na prévia é o pedido
            assert!((norm(sub(a[1].q, a[1].p)) - v.barras[0]).abs() < 1e-6 && (norm(sub(a[2].q, a[2].p)) - v.barras[1]).abs() < 1e-6, "{nome}");
            assert!(caixa_da_vista(&est).is_some());
        }
    }

    #[test]
    fn chapa_da_previa_e_fechada_e_virada_para_fora() {
        let est = com("barras");
        let mut t = vec![];
        let b = Barra { p: [0.; 3], q: [50., 0., 0.], eixo: [0., 0., 1.], camada: 0., fixa: false };
        chapa(&mut t, &b, &est.secao, &fenkra_montagem::Placement::default(), [1.; 4]);
        // volume pelos triângulos: positivo só com as faces para fora
        let vol: f32 = t.chunks(3).map(|t| Vec3::from(t[0].pos).dot(Vec3::from(t[1].pos).cross(Vec3::from(t[2].pos))) / 6.).sum();
        let (l, e) = (est.secao.largura as f32, est.secao.espessura as f32);
        let certo = (50. * l + std::f32::consts::PI * l * l / 4.) * e;
        assert!((vol / certo - 1.).abs() < 0.02, "{vol} e {certo}");
    }

    #[test]
    fn olhais_aparecem_nas_pontas_da_biela_fora_do_plano() {
        let mut t = vec![];
        esfera(&mut t, [3., 0., 0.], 5., &fenkra_montagem::Placement::default(), [1.; 4]);
        let vol: f32 = t.chunks(3).map(|t| Vec3::from(t[0].pos).dot(Vec3::from(t[1].pos).cross(Vec3::from(t[2].pos))) / 6.).sum();
        assert!((vol / (4. / 3. * std::f32::consts::PI * 125.) - 1.).abs() < 0.06, "{vol}");
        assert!(com("barras").vista.unwrap().plano() && !com("barras_cruzado").vista.unwrap().plano());
    }

    #[test]
    fn criar_poe_o_mecanismo_na_montagem_e_desfazer_tira() {
        let est = com("barras");
        let dir = std::env::temp_dir().join(format!("fenkra_barras4_ui_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut st = AsmState::new(fenkra_montagem::Assembly::new("t"), Some(dir.join("t.fka")));
        let motor = criar(&mut st, &est, &dir).unwrap();
        assert!(st.asm.joints.len() == 4 && st.asm.joints.iter().any(|j| j.id == motor));
        assert!(st.cache.e_pendente(&dir.join("barras_manivela.fkp")) && !dir.join("barras_manivela.fkp").exists());
        assert_eq!(prefixo_livre(&st, &dir), "barras2_");
        assert!(st.undo.pop().unwrap().nodes.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn textos_do_painel_tem_traducao() {
        let fonte = include_str!("asm_barras4.rs").split("#[cfg(test)]").next().unwrap();
        let mut n = 0;
        for chave in ["tr(\"", "section(ui, \""] {
            for p in fonte.split(chave).skip(1) {
                let t = &p[..p.find('"').unwrap()];
                assert!(crate::i18n::tem_traducao(t), "sem tradução: {t}");
                n += 1;
            }
        }
        assert!(n > 60, "{n}");
        for c in Classe::TODAS {
            assert!(crate::i18n::tem_traducao(c.nome()) && crate::i18n::tem_traducao(explica(c)), "{}", c.nome());
        }
    }
}
