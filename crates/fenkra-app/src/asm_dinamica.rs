// SPDX-License-Identifier: LGPL-2.1-or-later
//! Estudo de movimento com peso, torque, atrito e contato: a seção "Peso e forças" do painel.
//!
//! Os quadros calculados aqui tocam no mesmo cursor de tempo do estudo; os gráficos mostram a reação
//! e o torque da junta escolhida. A conta anda em outra linha de execução e pode ser parada.

use crate::app::fmt;
use crate::asm_ui::AsmState;
use crate::i18n::tr;
use crate::ui_ext::dec;
use eframe::egui::{self, RichText};
use fenkra_core::Id;
use fenkra_montagem::dinamica::{self, AtritoJunta, Cenario, Contato, EsforcoJunta, Resultado};
use fenkra_montagem::kin::{Frame, Grau, Joint};
use fenkra_montagem::{norm, NodeKind};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

struct Calculo {
    fio: std::thread::JoinHandle<Result<Resultado, String>>,
    cenario: Cenario,
    parar: Arc<AtomicBool>,
    /// milésimos já feitos
    feito: Arc<AtomicU32>,
}

/// O que a pessoa pediu e o último resultado.
#[derive(Default)]
pub struct Forcas {
    sem_peso: bool,
    esforco: HashMap<Id, String>,
    /// coeficiente e raio (mm)
    atrito: HashMap<Id, [f64; 2]>,
    contatos: Vec<(Id, Id, f64)>,
    novo: [Option<Id>; 2],
    /// calcula assim que o painel aparecer (captura sem mouse)
    pub pedir: bool,
    junta: Option<Id>,
    calculo: Option<Calculo>,
    pronto: Option<Arc<Resultado>>,
    /// tensão numa peça, com a conta que está em `pronto`
    pub tensao: crate::asm_tensao::Estado,
    erro: Option<String>,
}

impl Forcas {
    /// O movimento na tela veio das forças, e não de comandos.
    pub fn tem_resultado(&self) -> bool {
        self.pronto.is_some()
    }
}

/// Grau em que a junta recebe torque (giro) ou força (curso).
fn grau(j: &Joint) -> Option<Grau> {
    [Grau::Giro, Grau::Curso].into_iter().find(|g| j.kind.graus().contains(g))
}

fn cenario(st: &mut AsmState) -> Result<Cenario, String> {
    let mut ce = pedido(st);
    let dir = st.dir();
    dinamica::carregar(&st.asm, dir.as_deref(), &mut st.cache, &mut ce)?;
    Ok(ce)
}

/// O que a pessoa pediu na seção, ainda sem a massa das peças.
pub fn pedido(st: &AsmState) -> Cenario {
    let f = &st.estudo.forcas;
    let mut ce = Cenario::default();
    if f.sem_peso {
        ce.gravidade = [0.; 3];
    }
    for j in st.asm.joints.iter().filter(|j| !j.suppressed) {
        let Some(g) = grau(j) else { continue };
        if let Some(e) = f.esforco.get(&j.id).filter(|e| !e.trim().is_empty()) {
            ce.esforcos.push(EsforcoJunta { junta: j.id, grau: g, formula: e.clone() });
        }
        if let Some([mi, raio]) = f.atrito.get(&j.id).filter(|a| a[0] > 0.) {
            ce.atritos.push(AtritoJunta { junta: j.id, mi: *mi, raio: *raio });
        }
    }
    ce.contatos = f.contatos.iter().filter(|(a, b, _)| st.asm.node(*a).is_some() && st.asm.node(*b).is_some()).map(|(a, b, mi)| Contato { a: *a, b: *b, atrito: *mi, restituicao: 0. }).collect();
    ce
}

fn calcular(st: &mut AsmState, ctx: &egui::Context) {
    // parte sempre da posição de repouso, e não do quadro que estava na tela
    let (t1, n) = (st.sim_t1, st.sim_steps);
    crate::asm_estudo::repor_posicoes(st);
    st.estudo.forcas.pronto = None;
    st.estudo.forcas.tensao.limpar();
    let ce = match cenario(st) {
        Ok(c) => c,
        Err(e) => {
            st.estudo.forcas.erro = Some(e);
            return;
        }
    };
    st.estudo.forcas.erro = None;
    let (parar, feito) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicU32::new(0)));
    let cenario = ce.clone();
    let (p, f, a, tela) = (parar.clone(), feito.clone(), st.asm.clone(), ctx.clone());
    let fio = std::thread::spawn(move || {
        let r = dinamica::simular(&a, &ce, t1, n, |x| {
            f.store((x * 1000.) as u32, Ordering::Relaxed);
            !p.load(Ordering::Relaxed)
        });
        tela.request_repaint();
        r
    });
    st.estudo.forcas.calculo = Some(Calculo { fio, cenario, parar, feito });
}

fn receber(st: &mut AsmState) {
    let Some(c) = st.estudo.forcas.calculo.take_if(|c| c.fio.is_finished()) else { return };
    let parado = c.parar.load(Ordering::Relaxed);
    match c.fio.join() {
        Ok(Ok(r)) => {
            st.sim_rest = Some(st.asm.nodes.iter().map(|n| (n.id, n.placement)).collect());
            st.sim_frames = r.instantes.iter().map(|i| Frame { t: i.t, placements: i.lugares.clone(), ok: i.erro < 0.1 }).collect();
            st.sim_t = 0.;
            st.sim_play = true;
            st.estudo.forcas.pronto = Some(Arc::new(r));
            st.estudo.forcas.tensao.novo_movimento(c.cenario);
        }
        Ok(Err(_)) if parado => {}
        Ok(Err(e)) => st.estudo.forcas.erro = Some(e),
        Err(_) => st.estudo.forcas.erro = Some(tr("a conta parou por um erro interno").into()),
    }
}

/// A seção do painel.
pub fn secao(st: &mut AsmState, ui: &mut egui::Ui) {
    receber(st);
    crate::editor::section(ui, "Peso e forças");
    ui.label(RichText::new(tr("Peças rígidas, com a massa do material. As posições partem das de agora.")).weak().small());
    let f = &mut st.estudo.forcas;
    let mut peso = !f.sem_peso;
    ui.checkbox(&mut peso, tr("Peso das peças")).on_hover_text(tr("Gravidade para baixo no eixo Z, 9,81 m/s²"));
    f.sem_peso = !peso;
    for j in st.asm.joints.iter().filter(|j| !j.suppressed) {
        let Some(g) = grau(j) else { continue };
        ui.label(RichText::new(&j.name).small().strong());
        ui.horizontal_wrapped(|ui| {
            let (rotulo, un) = if g == Grau::Giro { ("Torque", "N·m") } else { ("Força", "N") };
            ui.label(RichText::new(tr(rotulo)).small());
            ui.add(egui::TextEdit::singleline(f.esforco.entry(j.id).or_default()).desired_width(70.).hint_text("0"))
                .on_hover_text(tr("Número ou fórmula: t é o tempo, q a posição e v a velocidade. -0.5*q é uma mola; -0.1*v é um amortecedor."));
            ui.label(RichText::new(un).small());
            let a = f.atrito.entry(j.id).or_insert([0., 5.]);
            ui.label(RichText::new(tr("Atrito")).small());
            ui.add(crate::ui_ext::dv(&mut a[0]).range(0.0..=5.0).speed(0.01).max_decimals(3).dica(tr("Coeficiente de atrito dentro da junta; 0 é sem atrito")));
            if g == Grau::Giro && a[0] > 0. {
                ui.add(crate::ui_ext::dv(&mut a[1]).range(0.0..=10000.0).speed(0.2).prefix("r ").suffix(" mm").dica(tr("Raio do pino, ou da rampa da dobradiça, onde as peças escorregam")));
            }
        });
    }
    ui.label(RichText::new(tr("Peças que se empurram")).small().strong()).on_hover_text(tr("Sem um par aqui, as peças se atravessam na simulação"));
    let mut tirar = None;
    for (i, (a, b, mi)) in f.contatos.iter_mut().enumerate() {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("{} ↔ {}", st.asm.name_of(*a), st.asm.name_of(*b))).small());
            ui.add(crate::ui_ext::dv(mi).range(0.0..=5.0).speed(0.01).max_decimals(3).prefix("µ ").dica(tr("Coeficiente de atrito entre as duas peças")));
            if ui.small_button("✕").on_hover_text(tr("Tirar este par")).clicked() {
                tirar = Some(i);
            }
        });
    }
    if let Some(i) = tirar {
        f.contatos.remove(i);
    }
    let comps: Vec<(Id, String)> = st.asm.nodes.iter().filter(|n| matches!(n.kind, NodeKind::Part { .. })).map(|n| (n.id, n.name.clone())).collect();
    ui.horizontal_wrapped(|ui| {
        for (k, novo) in f.novo.iter_mut().enumerate() {
            let nome = novo.and_then(|c| comps.iter().find(|x| x.0 == c)).map_or_else(|| tr("escolher peça…").to_string(), |x| x.1.clone());
            egui::ComboBox::from_id_salt(("dinamica_par", k)).width(96.).selected_text(nome).show_ui(ui, |ui| {
                for (id, n) in &comps {
                    ui.selectable_value(novo, Some(*id), n);
                }
            });
        }
        if let [Some(a), Some(b)] = f.novo {
            let repetido = f.contatos.iter().any(|c| (c.0 == a && c.1 == b) || (c.0 == b && c.1 == a));
            if ui.add_enabled(a != b && !repetido, egui::Button::new(tr("Juntar par"))).clicked() {
                f.contatos.push((a, b, 0.15));
                f.novo = [None; 2];
            }
        }
    });
    if let Some(c) = &f.calculo {
        ui.horizontal(|ui| {
            ui.add(egui::ProgressBar::new(c.feito.load(Ordering::Relaxed) as f32 / 1000.).desired_width(120.));
            if ui.button(tr("Parar")).clicked() {
                c.parar.store(true, Ordering::Relaxed);
            }
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    } else if std::mem::take(&mut f.pedir) | ui.button(tr("⏺ Calcular com forças")).on_hover_text(tr("Usa a duração e os quadros do Tempo. Junta com comando vira motor, e o gráfico mostra o torque dele.")).clicked() {
        let ctx = ui.ctx().clone();
        calcular(st, &ctx);
    }
    if let Some(e) = &st.estudo.forcas.erro {
        ui.label(RichText::new(crate::i18n::tr_msg(e)).small().color(crate::theme::st_warn()));
        crate::ajudar::botao(ui, "Peso e forças", e);
    }
    graficos(st, ui);
    if let Some(r) = st.estudo.forcas.pronto.clone() {
        crate::asm_tensao::secao(st, ui, &r);
    }
}

/// Reação, torque e posição da junta escolhida.
fn graficos(st: &mut AsmState, ui: &mut egui::Ui) {
    if st.sim_frames.is_empty() {
        st.estudo.forcas.pronto = None;
        st.estudo.forcas.tensao.limpar();
    }
    let (t1, t) = (st.sim_t1, st.sim_t);
    let f = &mut st.estudo.forcas;
    let Some(r) = &f.pronto else { return };
    if r.hiperestatico {
        ui.label(RichText::new(tr("Há apoios sobrando: a soma das reações está certa, mas a divisão entre as juntas depende da rigidez das peças.")).small().weak());
    }
    let js: Vec<&Joint> = st.asm.joints.iter().filter(|j| !j.suppressed).collect();
    let Some(j) = f.junta.and_then(|i| js.iter().find(|j| j.id == i)).or(js.first()).copied() else { return };
    egui::ComboBox::from_id_salt("dinamica_junta").selected_text(&j.name).show_ui(ui, |ui| {
        for x in &js {
            ui.selectable_value(&mut f.junta, Some(x.id), &x.name);
        }
    });
    let serie = |g: &dyn Fn(&dinamica::EstadoJunta) -> f64| -> Vec<(f64, f64)> { r.instantes.iter().filter_map(|i| Some((i.t, g(i.juntas.get(&j.id)?)))).collect() };
    let giro = grau(j) != Some(Grau::Curso);
    let cor = crate::theme::accent(ui.visuals());
    let forca = serie(&|e| norm(e.forca));
    let pico = forca.iter().map(|x| x.1).fold(0., f64::max);
    ui.label(RichText::new(dec(format!("{}: {} N", tr("Maior reação"), fmt(pico)))).small());
    crate::asm_estudo::grafico(ui, tr("Reação da junta"), "N", &forca, t1, t, cor);
    if giro {
        crate::asm_estudo::grafico(ui, tr("Posição"), "°", &serie(&|e| e.giro), t1, t, cor);
    } else {
        crate::asm_estudo::grafico(ui, tr("Posição"), "mm", &serie(&|e| e.curso), t1, t, cor);
    }
    if j.drive_angle.is_some() || j.drive_len.is_some() {
        crate::asm_estudo::grafico(ui, tr("Esforço do motor"), if giro { "N·m" } else { "N" }, &serie(&|e| e.comando), t1, t, cor);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn textos_da_secao_tem_traducao() {
        let fonte = include_str!("asm_dinamica.rs").split("#[cfg(test)]").next().unwrap();
        let mut n = 0;
        for p in fonte.split("tr(\"").skip(1) {
            let t = &p[..p.find('"').unwrap()];
            assert!(crate::i18n::tem_traducao(t), "sem tradução: {t}");
            n += 1;
        }
        assert!(n > 15);
        for t in ["Torque", "Força", "Peso e forças"] {
            assert!(crate::i18n::tem_traducao(t), "sem tradução: {t}");
        }
    }
}
