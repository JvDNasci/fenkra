// SPDX-License-Identifier: LGPL-2.1-or-later
//! B167: a sequência de dobra em 3D, dentro da aba "Sequência de dobra" da fabricação da chapa. Ligada,
//! a peça sai da cena e entra a chapa entre o punção, a matriz e a dobradeira, no passo e na abertura
//! escolhidos. A conferência de choque corre fora da thread da tela e pode ser cancelada.
//! O motor é `fenkra_solidos::chapa_dobra_3d`.

use crate::cam_cena::{cor, f3, tinge};
use crate::i18n::tr;
use crate::render::{push_wide, MeshVertex, Scene};
use eframe::egui::{self, RichText, Visuals};
use fenkra_core::ferramental::Dobradeira;
use fenkra_core::trabalho::Controle;
use fenkra_solidos::chapa_dobra_3d::{conferir, feitas_antes, montar, passos_da, Corpo, Modelo, PassoMaquina, ResultadoPasso, PASSO_GRAU};
use fenkra_solidos::chapa_dobra_sim::{Ferramental, Simulacao};
use fenkra_solidos::fenkra_malha::Malha;
use fenkra_solidos::planificada::Planificada;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// Segundos para a chapa ir de aberta a dobrada ao tocar.
const DURACAO: f32 = 2.5;

struct Dados {
    plana: Planificada,
    sim: Simulacao,
    fer: Ferramental,
    maquina: Dobradeira,
    modelo: Result<Modelo, String>,
    passos: Vec<Result<PassoMaquina, String>>,
}

type Resposta = Option<Vec<ResultadoPasso>>;

#[derive(Default)]
struct Vista {
    ligada: bool,
    /// a seção foi desenhada neste quadro; sem isso a vista se desliga sozinha
    visto: bool,
    suja: bool,
    enquadrar: bool,
    maquina: Option<Dobradeira>,
    dados: Option<Dados>,
    calculo: Option<(Receiver<Resposta>, Controle)>,
    resultado: Option<Result<Vec<ResultadoPasso>, String>>,
    passo: usize,
    /// 0 = chapa plana, 1 = dobra pronta
    abertura: f32,
    tocando: bool,
}

thread_local! {
    static V: RefCell<Vista> = RefCell::new(Vista { abertura: 1., ..Default::default() });
}

impl Vista {
    fn parar(&mut self) {
        if let Some((_, c)) = self.calculo.take() {
            c.cancelar();
        }
        self.tocando = false;
    }

    fn calcular(&mut self, ctx: &egui::Context) {
        self.parar();
        self.resultado = None;
        let Some(d) = &self.dados else { return };
        let Ok(modelo) = d.modelo.clone() else { return };
        let (sim, passos, maquina) = (d.sim.clone(), d.passos.clone(), d.maquina.clone());
        let (tx, rx) = channel();
        let ctl = Controle::novo();
        let (c, tela) = (ctl.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = conferir(&modelo, &sim, &passos, &maquina, &c);
            let _ = tx.send(r);
            tela.request_repaint();
        });
        self.calculo = Some((rx, ctl));
    }

    fn receber(&mut self) {
        let Some((rx, _)) = &self.calculo else { return };
        match rx.try_recv() {
            Ok(r) => {
                self.calculo = None;
                self.resultado = r.map(Ok);
                self.suja = true;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.calculo = None;
                self.resultado = Some(Err(tr("A conferência parou por erro interno; nada foi conferido.").into()));
            }
        }
    }
}

pub fn ligada() -> bool {
    V.with(|v| v.borrow().ligada)
}

/// Captura sem mouse: liga a vista com a última dobra pronta.
pub fn demo() {
    V.with(|v| {
        let mut v = v.borrow_mut();
        (v.ligada, v.suja, v.enquadrar, v.passo) = (true, true, true, usize::MAX);
    });
}

/// Fim do quadro da janela: a cena mudou? e precisa enquadrar?
pub fn mudou() -> (bool, bool) {
    V.with(|v| {
        let mut v = v.borrow_mut();
        if v.ligada && !v.visto {
            v.parar();
            (v.ligada, v.suja, v.enquadrar) = (false, true, true);
            (v.dados, v.resultado) = (None, None);
        }
        v.visto = false;
        (std::mem::take(&mut v.suja), std::mem::take(&mut v.enquadrar))
    })
}

/// Escolha da dobradeira da biblioteca. Devolve a que acabou de ser escolhida.
pub fn escolher_maquina(ui: &mut egui::Ui) -> Option<Dobradeira> {
    V.with(|v| {
        let mut v = v.borrow_mut();
        let bib = crate::ferramental_ui::em_uso();
        let atual = v.maquina.as_ref().map(|m| m.nome.clone()).unwrap_or_default();
        let nova = crate::ferramental_ui::escolher(ui, "fab_bib_maquina", &atual, &bib.dobradeiras, crate::ferramental_ui::Categoria::Dobradeira);
        if nova.is_some() {
            v.maquina = nova.clone();
        }
        nova
    })
}

pub fn secao(ui: &mut egui::Ui, plana: &Planificada, sim: &Simulacao, fer: &Ferramental) {
    V.with(|v| desenhar(ui, &mut v.borrow_mut(), plana, sim, fer));
}

fn desenhar(ui: &mut egui::Ui, v: &mut Vista, plana: &Planificada, sim: &Simulacao, fer: &Ferramental) {
    v.visto = true;
    crate::editor::section(ui, "Sequência em 3D");
    if ui.checkbox(&mut v.ligada, tr("Ver na máquina")).on_hover_text(tr("Troca a peça pela chapa dobrando passo a passo entre o punção, a matriz e a dobradeira, e confere o choque de cada aba.")).changed() {
        (v.suja, v.enquadrar) = (true, true);
        if !v.ligada {
            v.parar();
        }
    }
    if !v.ligada {
        return;
    }
    let Some(maquina) = v.maquina.clone().or_else(|| crate::ferramental_ui::em_uso().dobradeiras.first().cloned()) else {
        ui.label(RichText::new(tr("A biblioteca não tem dobradeira: cadastre uma em Máquinas e ferramentas.")).color(crate::theme::st_warn()));
        return;
    };
    v.maquina = Some(maquina.clone());
    let em_dia = v.dados.as_ref().is_some_and(|d| d.sim == *sim && d.fer == *fer && d.maquina == maquina && d.plana == *plana);
    if !em_dia {
        v.dados = Some(Dados { modelo: montar(plana), passos: passos_da(sim, fer), plana: plana.clone(), sim: sim.clone(), fer: fer.clone(), maquina });
        v.suja = true;
        v.calcular(ui.ctx());
    }
    v.receber();
    let Some(d) = &v.dados else { return };
    let modelo = match &d.modelo {
        Ok(m) => m,
        Err(e) => {
            ui.label(RichText::new(crate::i18n::tr_msg(&e).to_string()).color(crate::theme::st_warn()));
            return;
        }
    };
    let n = d.passos.len();
    if n == 0 {
        ui.label(RichText::new(tr("A sequência não tem dobra.")).weak());
        return;
    }
    if d.maquina.sugestao {
        ui.label(RichText::new(tr("Dobradeira de exemplo, sem fonte: confira as medidas da sua.")).small().color(crate::theme::st_warn()));
    }
    // a demonstração pede "o último": o último passo que a máquina consegue montar, para a vista aparecer
    if v.passo == usize::MAX {
        v.passo = d.passos.iter().rposition(|p| p.is_ok()).unwrap_or(n - 1);
        v.suja = true;
    }
    let (passo, abertura) = (v.passo.min(n - 1), v.abertura);
    let mut novo = (passo, abertura);
    ui.horizontal(|ui| {
        if ui.add_enabled(passo > 0, egui::Button::new("◀")).on_hover_text(tr("Dobra anterior")).clicked() {
            novo.0 = passo - 1;
        }
        ui.label(format!("{} {} / {n} · {} {}", tr("passo"), passo + 1, tr("dobra"), d.sim.passos[passo].ordem_dobra));
        if ui.add_enabled(passo + 1 < n, egui::Button::new("▶")).on_hover_text(tr("Próxima dobra")).clicked() {
            novo.0 = passo + 1;
        }
        if ui.button(if v.tocando { tr("Parar") } else { tr("Tocar") }).on_hover_text(tr("Mostra a sequência inteira, dobra por dobra.")).clicked() {
            v.tocando = !v.tocando;
            if v.tocando {
                novo = (0, 0.);
            }
        }
    });
    let mut pct = novo.1 * 100.;
    if ui.add(crate::ui_ext::slider(&mut pct, 0.0..=100.0).suffix(" %").text(tr("Abertura"))).on_hover_text(tr("Quanto da dobra já foi feita nesta vista.")).changed() {
        novo.1 = pct / 100.;
        v.tocando = false;
    }
    if v.tocando {
        novo.1 += ui.input(|i| i.stable_dt).min(0.1) / DURACAO;
        if novo.1 >= 1. {
            if novo.0 + 1 < n {
                novo = (novo.0 + 1, 0.);
            } else {
                novo.1 = 1.;
                v.tocando = false;
            }
        }
        ui.ctx().request_repaint();
    }
    // mudou o passo ou a abertura: a cena é refeita
    if novo != (v.passo, v.abertura) {
        (v.passo, v.abertura) = novo;
        v.suja = true;
    }
    let mut cancelar = false;
    let mut refazer = false;
    if let Some((_, c)) = &v.calculo {
        ui.horizontal(|ui| {
            ui.add(egui::ProgressBar::new(c.fracao().unwrap_or(0.)).desired_width(180.).text(tr("Conferindo choques…")));
            cancelar = ui.button(tr("Cancelar")).clicked();
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    } else {
        match &v.resultado {
            None => refazer = ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Choque não conferido.")).color(crate::theme::st_warn()));
                ui.button(tr("Conferir")).clicked()
            }).inner,
            Some(Err(e)) => {
                ui.label(RichText::new(e).color(crate::theme::st_err()));
                crate::ajudar::botao(ui, "Sequência de dobras", e);
            }
            Some(Ok(r)) => resumo(ui, d, r),
        }
    }
    ui.label(RichText::new(format!("{} · {} {PASSO_GRAU:.0}°. {}", tr("Experimental"), tr("Conferência por amostragem, a cada"), tr("Abas sem raio de dobra; aba contra aba não é conferida. Faça uma peça de teste antes de produzir."))).small().weak());
    if modelo.furos {
        ui.label(RichText::new(tr("Os furos contam como material nesta conferência.")).small().weak());
    }
    if cancelar {
        v.parar();
    }
    if refazer {
        v.calcular(ui.ctx());
    }
}

fn resumo(ui: &mut egui::Ui, d: &Dados, r: &[ResultadoPasso]) {
    let mut limpo = true;
    for (n, (x, p)) in r.iter().zip(&d.sim.passos).enumerate() {
        let onde = format!("{} {} · {} {}", tr("passo"), n + 1, tr("dobra"), p.ordem_dobra);
        if let Some(e) = &x.nao_conferido {
            limpo = false;
            ui.label(RichText::new(format!("? {onde}: {}", crate::i18n::tr_msg(&e).to_string())).small().color(crate::theme::st_warn()));
        }
        for c in Corpo::TODOS {
            // o menor ângulo entre as abas que batem neste corpo
            if let Some(a) = x.choques.iter().filter(|y| y.corpo == c).map(|y| y.angulo).min_by(f64::total_cmp) {
                limpo = false;
                ui.label(RichText::new(format!("✖ {onde}: {} {} ({a:.0}°)", tr("a aba bate:"), tr(c.nome()))).small().color(crate::theme::st_err()));
            }
        }
        if p.aba < p.aba_minima {
            limpo = false;
            ui.label(RichText::new(crate::app::loc(format!("✖ {onde}: {} {:.1} < {:.1} mm", tr("aba menor que a mínima"), p.aba, p.aba_minima))).small().color(crate::theme::st_err()));
        }
    }
    if limpo {
        ui.label(RichText::new(tr("Nenhum choque nas posições conferidas.")).color(crate::theme::st_ok()));
    }
}

/// Põe a malha na cena: opaca, ou como véu quando `alfa` é menor que 1. Com as arestas vivas.
pub(crate) fn malha_na_cena(m: &Malha, s: &mut Scene, c: [f32; 4], linha: [f32; 4], alfa: f32) {
    let mut viz: HashMap<(u32, u32), (glam::Vec3, bool)> = HashMap::new();
    for t in &m.tris {
        let p = t.map(|i| glam::Vec3::from(f3(m.pos[i as usize])));
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        let v = p.map(|q| MeshVertex { pos: q.to_array(), nrm: n.to_array(), col: [c[0], c[1], c[2], alfa], mat: [0.7, 0., 1., 0.] });
        if alfa < 1. {
            s.ghost.extend(v);
        } else {
            let base = s.mesh.len() as u32;
            s.mesh.extend(v);
            s.indices.extend([base, base + 1, base + 2]);
        }
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            // viva até aparecer o vizinho no mesmo plano
            viz.entry((a.min(b), a.max(b))).and_modify(|x| x.1 = x.0.dot(n) < 0.9).or_insert((n, true));
        }
    }
    for ((a, b), (_, viva)) in viz {
        if viva {
            push_wide(&mut s.wide, &[f3(m.pos[a as usize]), f3(m.pos[b as usize])], linha, 1.2, 0);
        }
    }
}

/// Com a vista ligada, a máquina toma o lugar da peça.
pub fn na_cena(vis: &Visuals, s: &mut Scene) {
    V.with(|v| {
        let v = v.borrow();
        let Some(d) = v.dados.as_ref().filter(|_| v.ligada) else { return };
        let Ok(modelo) = &d.modelo else { return };
        let n = v.passo.min(d.passos.len().saturating_sub(1));
        let Some(Ok(p)) = d.passos.get(n) else { return };
        let ang = p.angulo * f64::from(v.abertura.clamp(0., 1.));
        let q = modelo.quadro(&feitas_antes(&d.sim, n, modelo.dobras.len()), p, &d.maquina, ang);
        s.mesh.clear();
        s.indices.clear();
        s.edges.clear();
        s.lines.clear();
        s.overlay.clear();
        s.wide.clear();
        s.fill.clear();
        s.ghost.clear();
        let choques = match &v.resultado {
            Some(Ok(r)) => r.get(n).map(|x| x.choques.as_slice()).unwrap_or_default(),
            _ => &[],
        };
        let (erro, linha) = (cor(crate::theme::st_err()), cor(vis.text_color()));
        let chapa = tinge(cor(crate::theme::papel_neutro()), cor(crate::theme::accent(vis)), 0.45);
        for (i, m) in q.paineis.iter().enumerate() {
            let bate = choques.iter().any(|c| c.painel == i && c.angulo <= ang + 1e-9);
            malha_na_cena(m, s, if bate { erro } else { chapa }, linha, 1.);
        }
        // a máquina pode ter metros: aparece só o trecho perto da chapa, para a dobra encher a vista
        let chapa_caixa = q.paineis.iter().filter_map(|m| m.caixa()).reduce(|x, y| ([0, 1, 2].map(|k| x.0[k].min(y.0[k])), [0, 1, 2].map(|k| x.1[k].max(y.1[k]))));
        let mut perto = chapa_caixa;
        for (c, m) in &q.maquina {
            let bate = choques.iter().any(|x| x.corpo == *c && x.angulo <= ang + 1e-9);
            let estrutura = matches!(c, Corpo::Avental | Corpo::Mesa);
            let mut m = m.clone();
            if let Some((lo, hi)) = chapa_caixa {
                let folga = 0.25 * (0..3).map(|k| (hi[k] - lo[k]).powi(2)).sum::<f64>().sqrt();
                for p in &mut m.pos {
                    *p = [0, 1, 2].map(|k| p[k].clamp(lo[k] - folga, hi[k] + folga));
                }
            }
            // ferramentas em cinza do tema; avental e mesa quase só no contorno
            let cinza = |k: f32| cor(vis.panel_fill.lerp_to_gamma(vis.text_color(), k));
            let tom = if bate { erro } else { cinza(if *c == Corpo::Puncao { 0.42 } else { 0.32 }) };
            let (traco, alfa) = if estrutura { (cinza(0.3), if bate { 0.2 } else { 0.05 }) } else { (linha, 1.) };
            malha_na_cena(&m, s, tom, traco, alfa);
            if !estrutura {
                perto = perto.zip(m.caixa()).map(|(x, y)| ([0, 1, 2].map(|k| x.0[k].min(y.0[k])), [0, 1, 2].map(|k| x.1[k].max(y.1[k]))));
            }
        }
        // enquadra a dobra: a chapa e o trecho das ferramentas junto dela
        s.bounds = perto.map(|(a, b)| (glam::Vec3::from(f3(a)), glam::Vec3::from(f3(b))));
    });
}
