// SPDX-License-Identifier: LGPL-2.1-or-later
//! B168: conferência do caminho e do aperto, no passo das instruções de montagem. As peças do passo saem
//! em linha reta contra o que já está montado, e as ferramentas da biblioteca são testadas em cada
//! fixador do passo. A malha é feita aqui, porque o kernel não troca de thread; a conta corre fora da
//! tela, com progresso e cancelar. O motor é `fenkra_montagem::sequencia`.

use crate::asm_ui::AsmState;
use crate::cam_cena::cor;
use crate::i18n::tr;
use crate::render::Scene;
use eframe::egui::{self, RichText, Visuals};
use fenkra_core::trabalho::Controle;
use fenkra_core::Id;
use fenkra_montagem::sequencia::{self, conferir_aperto, conferir_percurso, direcoes_livres, Aperto, Percorrido, Percurso};
use fenkra_montagem::varrido::Arquivos;
use fenkra_montagem::V3;
use std::cell::RefCell;
use std::thread::JoinHandle;

/// Desvio da malha das peças (mm).
const PRECISAO: f64 = 0.1;
/// Segundos entre duas olhadas nos arquivos das peças.
const CONFERIR: f64 = 1.;

enum Pronto {
    Conferido(Percorrido, Vec<Aperto>),
    Direcoes(Vec<V3>),
}

/// O que um resultado conferiu: passo, retrato das peças, caminho e passo da amostragem.
type Chave = (usize, u64, Percurso, f64);

struct Calculo {
    fio: JoinHandle<Result<Option<Pronto>, String>>,
    ctl: Controle,
    chave: Chave,
    sem_malha: Vec<String>,
}

struct Resultado {
    chave: Chave,
    pronto: Pronto,
    sem_malha: Vec<String>,
}

struct Estado {
    /// amostragem do caminho (mm)
    passo: f64,
    calculo: Option<Calculo>,
    resultado: Option<Resultado>,
    erro: Option<String>,
    /// quanto as peças do passo estão afastadas na tela (mm)
    pos: f64,
    /// ferramenta desenhada: (fixador, tentativa)
    ferramenta: Option<(usize, usize)>,
    /// passo das instruções em que `pos` e `ferramenta` valem
    onde: usize,
    arquivos: Arquivos,
    retrato: (f64, usize, u64),
    demo: bool,
}

impl Default for Estado {
    fn default() -> Self {
        Estado { passo: 2., calculo: None, resultado: None, erro: None, pos: 0., ferramenta: None, onde: usize::MAX, arquivos: Arquivos::default(), retrato: (f64::NEG_INFINITY, usize::MAX, 0), demo: std::env::var("FENKRA_DEMO_SEQUENCIA").is_ok() }
    }
}

thread_local! {
    static ST: RefCell<Estado> = RefCell::new(Estado::default());
}

/// Caminho de partida: a explosão do passo, ou 100 mm para cima.
fn de_partida(st: &AsmState, passo: usize) -> Percurso {
    let c = crate::asm_exibicao::centros(st);
    let tam = |v: &V3| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    st.asm.afastamento_do_passo(passo, &c).into_iter().map(|(_, v)| v).filter(|v| tam(v) > 1e-6).max_by(|a, b| tam(a).total_cmp(&tam(b))).map_or(Percurso { dir: [0., 0., 1.], dist: 100. }, |v| Percurso { dir: v.map(|x| x / tam(&v)), dist: tam(&v) })
}

fn comecar(e: &mut Estado, st: &mut AsmState, chave: Chave, procurar: bool, ctx: &egui::Context) {
    if let Some(c) = e.calculo.take() {
        c.ctl.cancelar();
    }
    (e.resultado, e.erro, e.ferramenta) = (None, None, None);
    let dir = st.dir();
    let cena = match sequencia::preparar(&st.asm, dir.as_deref(), &mut st.cache, chave.0, PRECISAO) {
        Ok(c) => c,
        Err(x) => {
            e.erro = Some(x);
            return;
        }
    };
    let ctl = Controle::novo();
    let bib = (*crate::ferramental_ui::em_uso()).clone();
    let (sinal, tela, sem_malha) = (ctl.clone(), ctx.clone(), cena.sem_malha.clone());
    let fio = std::thread::spawn(move || {
        let r = if procurar {
            direcoes_livres(&cena, chave.2.dist, chave.3, &sinal).map(|r| r.map(Pronto::Direcoes))
        } else {
            conferir_percurso(&cena, &chave.2, chave.3, &sinal).map(|r| r.and_then(|p| Some(Pronto::Conferido(p, conferir_aperto(&cena, &bib, &sinal)?))))
        };
        tela.request_repaint();
        r
    });
    e.calculo = Some(Calculo { fio, ctl, chave, sem_malha });
}

fn receber(e: &mut Estado) {
    let Some(c) = e.calculo.take_if(|c| c.fio.is_finished()) else { return };
    match c.fio.join() {
        Ok(Ok(Some(pronto))) => e.resultado = Some(Resultado { chave: c.chave, pronto, sem_malha: c.sem_malha }),
        Ok(Ok(None)) => e.erro = Some("conferência cancelada: nada foi conferido".into()),
        Ok(Err(x)) => e.erro = Some(x),
        Err(_) => e.erro = Some("a conferência parou por erro interno; nada foi conferido".into()),
    }
}

/// Afasta as peças do passo `pos` mm pelo caminho; zero devolve a vista do passo.
fn mover(st: &mut AsmState, passo: usize, p: &Percurso, pos: f64) {
    let c = crate::asm_exibicao::centros(st);
    st.live = st.asm.estado_do_passo(passo, &c);
    if pos > 0. {
        let vivas = st.asm.pecas_vivas(passo);
        let l = p.dir.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-9);
        st.live.offsets.retain(|(i, _)| !vivas.contains(i));
        st.live.offsets.extend(vivas.into_iter().map(|i: Id| (i, p.dir.map(|x| x / l * pos))));
    }
    st.dirty = true;
}

/// Seção do passo `i`. Devolve o caminho novo quando a pessoa o mudou.
pub fn secao(ui: &mut egui::Ui, st: &mut AsmState, i: usize) -> Option<Percurso> {
    let mut novo = None;
    egui::CollapsingHeader::new(tr("Caminho e aperto")).id_salt("instr_sequencia").default_open(std::env::var("FENKRA_DEMO_SEQUENCIA").is_ok()).show(ui, |ui| {
        ST.with(|s| novo = corpo(ui, st, &mut s.borrow_mut(), i));
    });
    novo
}

fn corpo(ui: &mut egui::Ui, st: &mut AsmState, e: &mut Estado, i: usize) -> Option<Percurso> {
    let guardado = st.asm.instrucoes.passos.get(i)?.percurso;
    let antes = guardado.unwrap_or_else(|| de_partida(st, i));
    let mut p = antes;
    if e.onde != i {
        (e.onde, e.pos, e.ferramenta) = (i, 0., None);
    }
    ui.horizontal(|ui| {
        ui.label(tr("Sai para")).on_hover_text(tr("Direção em que as peças deste passo saem do lugar, no sistema da montagem. Montar é o caminho ao contrário."));
        for (k, n) in ["X", "Y", "Z"].into_iter().enumerate() {
            ui.add(crate::ui_ext::dv(&mut p.dir[k]).speed(0.05).range(-1.0..=1.0).max_decimals(3).prefix(format!("{n} ")));
        }
    });
    egui::Grid::new("instr_seq").num_columns(2).show(ui, |ui| {
        ui.label(tr("Distância"));
        ui.add(crate::ui_ext::dv(&mut p.dist).speed(1.).range(1.0..=10000.0).suffix(" mm").max_decimals(1).dica(tr("Até onde as peças vão. Use o bastante para ficarem fora da montagem.")));
        ui.end_row();
        ui.label(tr("Conferir a cada"));
        ui.add(crate::ui_ext::dv(&mut e.passo).speed(0.1).range(0.1..=50.0).suffix(" mm").max_decimals(2).dica(tr("Distância entre duas posições conferidas. Menor acha obstáculo mais fino e demora mais.")));
        ui.end_row();
    });
    let agora = ui.input(|x| x.time);
    if agora - e.retrato.0 >= CONFERIR || e.retrato.1 != i {
        let dir = st.dir();
        e.retrato = (agora, i, sequencia::assinatura(&st.asm, dir.as_deref(), i, &mut e.arquivos));
    }
    let chave: Chave = (i, e.retrato.2, p, e.passo);
    receber(e);
    if e.calculo.as_ref().is_some_and(|c| c.chave != chave) {
        if let Some(c) = e.calculo.take() {
            c.ctl.cancelar();
        }
        e.erro = Some("o passo mudou durante a conferência: confira de novo".into());
    }
    // a direção achada muda o caminho de propósito; o resto do resultado vale só para o que foi conferido
    if e.resultado.as_ref().is_some_and(|r| r.chave != chave && !(matches!(r.pronto, Pronto::Direcoes(_)) && (r.chave.0, r.chave.1) == (chave.0, chave.1))) {
        (e.resultado, e.ferramenta) = (None, None);
        st.fantasma_novo = true;
    }
    let mut pedido = None;
    if let Some(c) = &e.calculo {
        ui.horizontal(|ui| {
            ui.add(egui::ProgressBar::new(c.ctl.fracao().unwrap_or(0.)).desired_width(150.).text(tr("Conferindo…")));
            if ui.button(tr("Cancelar")).clicked() {
                c.ctl.cancelar();
            }
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    } else {
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Conferir caminho e aperto")).on_hover_text(tr("Leva as peças pelo caminho contra o que já está montado e testa soquetes e chaves da biblioteca nos fixadores do passo.")).clicked() {
                pedido = Some(false);
            }
            if ui.button(tr("Procurar direção livre")).on_hover_text(tr("Testa os seis sentidos de X, Y e Z com esta distância.")).clicked() {
                pedido = Some(true);
            }
        });
    }
    if std::mem::take(&mut e.demo) {
        pedido = Some(false);
    }
    if let Some(procurar) = pedido {
        comecar(e, st, chave, procurar, ui.ctx());
    }
    if let Some(x) = &e.erro {
        ui.label(RichText::new(crate::i18n::tr_msg(&x).to_string()).color(crate::theme::st_warn()));
        crate::ajudar::botao(ui, "Sequência de montagem", x);
    }
    if let Some(r) = &e.resultado {
        if !r.sem_malha.is_empty() {
            ui.label(RichText::new(format!("? {}: {}", tr("sem sólido visível, não conferidas"), r.sem_malha.join(", "))).small().color(crate::theme::st_warn()));
        }
        match &r.pronto {
            Pronto::Direcoes(v) if v.is_empty() => drop(ui.label(RichText::new(tr("Nenhum dos seis sentidos sai sem bater. Tente uma direção inclinada ou divida o passo.")).color(crate::theme::st_err()))),
            Pronto::Direcoes(v) => {
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr("Saem sem bater:"));
                    for d in v {
                        if ui.button(nome_da_direcao(d)).on_hover_text(tr("Usa esta direção no passo.")).clicked() {
                            p.dir = *d;
                        }
                    }
                });
            }
            Pronto::Conferido(c, a) => {
                caminho_ui(ui, c);
                if let Some(f) = aperto_ui(ui, a, e.ferramenta) {
                    e.ferramenta = f;
                    st.fantasma_novo = true;
                    if e.pos > 0. {
                        e.pos = 0.;
                        mover(st, i, &p, 0.);
                    }
                }
            }
        }
    }
    let dist = p.dist;
    if ui.add(crate::ui_ext::slider(&mut e.pos, 0.0..=dist).suffix(" mm").text(tr("Ver no caminho"))).on_hover_text(tr("Afasta as peças do passo na vista. Não muda a montagem.")).changed() {
        e.ferramenta = None;
        mover(st, i, &p, e.pos);
    }
    ui.label(RichText::new(format!("{} · {}", tr("Experimental"), tr("Conferência por amostragem. O parafuso sai reto, sem girar; peças do mesmo passo não são conferidas entre si; menos de 1 mm³ em comum conta como contato."))).small().weak());
    (p != antes).then_some(p)
}

fn nome_da_direcao(d: &V3) -> String {
    let k = (0..3).find(|k| d[*k] != 0.).unwrap_or(0);
    format!("{}{}", if d[k] < 0. { "−" } else { "+" }, ["X", "Y", "Z"][k])
}

fn caminho_ui(ui: &mut egui::Ui, c: &Percorrido) {
    let linha = |ui: &mut egui::Ui, t: String, cor: egui::Color32| drop(ui.label(RichText::new(t).small().color(cor)));
    for p in &c.achados {
        let par = format!("{} × {}", p.nomes[0], p.nomes[1]);
        if let Some(x) = &p.erro {
            linha(ui, format!("? {par}: {} ({x})", tr("não conferido")), crate::theme::st_warn());
        }
        if p.montado > 0. {
            linha(ui, format!("⚠ {par}: {} ({:.0} mm³)", tr("já se atravessam montadas; só acuso se piorar"), p.montado), crate::theme::st_warn());
        }
        if let Some((s, v)) = p.choque {
            linha(ui, format!("✖ {par}: {} {s:.1} mm ({v:.0} mm³)", tr("batem a")), crate::theme::st_err());
        }
    }
    if c.pares == 0 {
        ui.label(RichText::new(tr("Nada montado antes deste passo: não há com o que bater.")).weak());
    } else if c.livre() {
        ui.label(RichText::new(format!("{} ({} {}, {} {})", tr("O caminho está livre nas posições conferidas."), c.pares, tr("pares"), c.posicoes, tr("posições"))).color(crate::theme::st_ok()));
    }
}

/// Lista dos fixadores. Devolve a ferramenta que a pessoa quer ver (ou esconder).
fn aperto_ui(ui: &mut egui::Ui, a: &[Aperto], vendo: Option<(usize, usize)>) -> Option<Option<(usize, usize)>> {
    let mut r = None;
    if a.is_empty() {
        ui.label(RichText::new(tr("Nenhum parafuso ou porca da biblioteca neste passo para testar o aperto.")).small().weak());
    }
    for (i, x) in a.iter().enumerate() {
        ui.label(RichText::new(format!("{} · {} {} mm", x.fixador.nome, tr("chave de"), x.fixador.s)).strong());
        if x.tentativas.is_empty() {
            ui.label(RichText::new(format!("? {}", tr("a biblioteca não tem ferramenta desta medida: não conferido"))).small().color(crate::theme::st_warn()));
        } else if !x.tentativas.iter().any(|t| t.cabe) {
            ui.label(RichText::new(format!("✖ {}", tr("nenhuma ferramenta da biblioteca entra"))).color(crate::theme::st_err()));
        }
        for (k, t) in x.tentativas.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                let on = vendo == Some((i, k));
                if ui.selectable_label(on, tr("Ver")).on_hover_text(tr("Mostra a ferramenta no lugar.")).clicked() {
                    r = Some((!on).then_some((i, k)));
                }
                let giro = t.giro.map(|g| format!(" · {} {g:.0}°", tr("giro livre"))).unwrap_or_default();
                let exemplo = if t.sugestao { format!(" ({})", tr("sugestão")) } else { String::new() };
                let bate = if t.cabe || t.bate.is_empty() { String::new() } else { format!(" · {} {}", tr("bate em"), t.bate.join(", ")) };
                let (sinal, cor) = if t.cabe { ("✔", crate::theme::st_ok()) } else { ("✖", crate::theme::st_err()) };
                ui.label(RichText::new(format!("{sinal} {}{exemplo}{giro}{bate}", t.nome)).small().color(cor));
            });
        }
    }
    r
}

/// A ferramenta escolhida, translúcida, no lugar do aperto.
pub fn na_cena(st: Option<&AsmState>, v: &Visuals, s: &mut Scene) {
    if st.is_none() || !crate::asm_instrucoes::aberto() {
        return;
    }
    ST.with(|e| {
        let e = e.borrow();
        let (Some((i, k)), Some(r)) = (e.ferramenta, &e.resultado) else { return };
        let Pronto::Conferido(_, a) = &r.pronto else { return };
        let Some(t) = a.get(i).and_then(|x| x.tentativas.get(k)) else { return };
        let c = cor(if t.cabe { crate::theme::papel_ferramenta() } else { crate::theme::st_err() });
        for m in &t.malhas {
            crate::chapa_dobra_vista::malha_na_cena(m, s, c, cor(v.text_color()), 0.55);
        }
    });
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn direcao_tem_sinal_e_eixo() {
        assert_eq!(nome_da_direcao(&[0., -1., 0.]), "−Y");
        assert_eq!(nome_da_direcao(&[1., 0., 0.]), "+X");
    }
}
