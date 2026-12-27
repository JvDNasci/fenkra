// SPDX-License-Identifier: LGPL-2.1-or-later
//! Análises extras da bancada Simulação: flambagem e fadiga (B160), forma mais leve (B133) e a ponte para
//! o CalculiX (B132). Todas partem do mesmo estudo; as contas rodam em fio próprio e se cancelam. O
//! resultado vale só para a identidade do modelo com que foi feito.

use crate::app::fmt;
use crate::i18n::tr;
use crate::render::{Camera, MeshVertex, Scene};
use crate::simulacao::Montado;
use crate::simulacao_ui::{balao, escala_auto, fraco, legenda, n3, texto_do_erro};
use crate::sup_analise::{paradas, rampa};
use crate::ui_ext::dv;
use eframe::egui::{self, Rect, RichText};
use fenkra_core::estudo::{BlocoFadiga, Estudo, FadigaEstudo};
use fenkra_simulacao::externo::{self, ErroExterno, Opcoes};
use fenkra_simulacao::fadiga::{self, Bloco, Curva};
use fenkra_simulacao::flambagem::{resolver_flambagem, Flambagem};
use fenkra_simulacao::topologia::{otimizar, Pedido, Topologia};
use fenkra_simulacao::{Controle, MalhaFechada, Modelo, Resultado};
use glam::Vec3;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// Volume final sugerido na otimização.
const VOLUME: f64 = 0.4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Qual {
    Flambagem,
    Fadiga,
    Forma,
    Externo,
}

/// O que o 3D mostra no lugar da peça.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Ver {
    #[default]
    Nada,
    Modo(usize),
    Dano,
    Forma,
    Externo,
}

enum Pronto {
    Flambagem(Flambagem),
    Forma(Topologia),
    Externo(Resultado),
    Gravado(PathBuf),
}

/// Conta em andamento; largar o fio cancela a conta.
struct Fio {
    qual: Qual,
    ctl: Controle,
    rx: Receiver<Result<Pronto, String>>,
    hash: u64,
}

impl Drop for Fio {
    fn drop(&mut self) {
        self.ctl.cancelar();
    }
}

struct Feito<T> {
    hash: u64,
    valor: T,
}

/// O que a bancada empresta às análises.
pub(crate) struct Dados<'a> {
    /// modelo sem nada faltando
    pub montado: Option<&'a Montado>,
    pub hash: u64,
    /// elemento do estudo e o menor que a otimização aceita bem
    pub h: Option<f64>,
    pub h_forma: Option<f64>,
    /// resultado estático em dia e o escoamento
    pub rodada: Option<(&'a Resultado, f64)>,
}

#[derive(Default)]
pub(crate) struct Avancada {
    fio: Option<Fio>,
    flambagem: Option<Feito<Flambagem>>,
    forma: Option<Feito<Topologia>>,
    externo: Option<Feito<Resultado>>,
    aviso: Option<(Qual, String, bool)>,
    pub ver: Ver,
    pub animar: bool,
    opcoes: Opcoes,
    /// caminho procurado e o que foi achado: não varre o PATH a cada quadro
    achado: Option<(String, Option<PathBuf>)>,
    /// demonstração: abre a seção e começa a conta
    pedir: Option<Qual>,
}

/// Os dados do arquivo no formato do cálculo.
fn curva_e_blocos(f: &FadigaEstudo) -> (Curva, Vec<Bloco>) {
    let c = Curva { pontos: f.curva.clone(), limite: f.limite, ruptura: f.ruptura };
    (c, f.blocos.iter().map(|b| Bloco { minimo: b.minimo, maximo: b.maximo, ciclos: b.ciclos }).collect())
}

fn texto_da_fadiga(e: fadiga::Erro) -> &'static str {
    match e {
        fadiga::Erro::PoucosPontos => "Digite ao menos dois pontos da curva S-N.",
        fadiga::Erro::PontoInvalido => "Ciclos e tensão de cada ponto precisam ser maiores que zero.",
        fadiga::Erro::ForaDeOrdem => "Ponha os pontos em ordem: mais ciclos, menos tensão.",
        fadiga::Erro::RupturaBaixa => "A ruptura precisa ser maior que a tensão do primeiro ponto.",
        fadiga::Erro::SemBloco => "Acrescente ao menos um trecho de carga.",
        fadiga::Erro::BlocoInvalido => "Em cada trecho, a carga máxima passa da mínima e há mais de zero ciclos.",
    }
}

/// Muitos ciclos em potência de dez; poucos por extenso.
fn texto_ciclos(v: f64) -> String {
    if !v.is_finite() {
        return tr("sem fim").to_string();
    }
    if v >= 1e6 {
        let e = v.log10().floor();
        return format!("{} · 10^{}", n3(v / 10f64.powf(e)), e as i32);
    }
    if v >= 100. { fmt(v.floor()) } else { n3(v) }
}

fn experimental(ui: &mut egui::Ui, por_que: &str) {
    ui.label(RichText::new(format!("⚠ {}: {}", tr("Experimental"), tr(por_que))).small().color(crate::theme::st_warn()));
}

fn texto_externo(e: &ErroExterno) -> String {
    match e {
        ErroExterno::Sim(e) => texto_do_erro(e),
        ErroExterno::Arquivo(t) => format!("{}: {t}", tr("Não foi possível gravar ou abrir")),
        ErroExterno::Falhou(t) => format!("{}: {t}", tr("O CalculiX parou com erro")),
        ErroExterno::Resultado(t) => format!("{}: {t}", tr("O CalculiX não entregou um resultado completo")),
    }
}

impl Avancada {
    pub fn demonstrar(&mut self, qual: &str) {
        self.pedir = match qual {
            "flambagem" => Some(Qual::Flambagem),
            "fadiga" => Some(Qual::Fadiga),
            "topologia" => Some(Qual::Forma),
            "calculix" => Some(Qual::Externo),
            _ => None,
        };
    }

    /// Há conta rodando.
    pub fn ocupada(&self) -> bool {
        self.fio.is_some()
    }

    /// Há algo destas análises para o 3D mostrar?
    pub fn a_vista(&self, hash: u64, em_dia: bool, estudo: &Estudo) -> bool {
        match self.ver {
            Ver::Nada => false,
            Ver::Modo(i) => self.flambagem.as_ref().is_some_and(|f| f.hash == hash && i < f.valor.modos.len()),
            Ver::Forma => self.forma.as_ref().is_some_and(|f| f.hash == hash),
            Ver::Externo => self.externo.as_ref().is_some_and(|f| f.hash == hash),
            Ver::Dano => em_dia && dados_da_fadiga(estudo).is_some(),
        }
    }

    fn comecar(&mut self, ctx: &egui::Context, qual: Qual, hash: u64, conta: impl FnOnce(&Controle) -> Result<Pronto, String> + Send + 'static) {
        let ctl = Controle::default();
        let (tx, rx) = channel();
        let (c, ctx) = (ctl.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(conta(&c));
            ctx.request_repaint();
        });
        self.aviso = None;
        self.fio = Some(Fio { qual, ctl, rx, hash });
    }

    /// Recolhe o que terminou e larga a conta de um modelo que mudou.
    fn recolher(&mut self, hash: u64) {
        let Some(f) = &self.fio else { return };
        let qual = f.qual;
        if f.hash != hash {
            self.fio = None;
            self.aviso = Some((qual, tr("A peça ou o estudo mudou durante o cálculo, e ele foi cancelado.").into(), true));
            return;
        }
        let r = match f.rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(tr("o cálculo parou sem responder").into()),
        };
        self.fio = None;
        match r {
            Ok(Pronto::Flambagem(v)) => {
                self.ver = if v.modos.is_empty() { Ver::Nada } else { Ver::Modo(0) };
                self.flambagem = Some(Feito { hash, valor: v });
            }
            Ok(Pronto::Forma(v)) => {
                self.forma = Some(Feito { hash, valor: v });
                self.ver = Ver::Forma;
            }
            Ok(Pronto::Externo(v)) => {
                self.externo = Some(Feito { hash, valor: v });
                self.ver = Ver::Externo;
            }
            Ok(Pronto::Gravado(p)) => self.aviso = Some((qual, format!("{}: {}", tr("Gravado"), p.display()), false)),
            Err(e) => self.aviso = Some((qual, e, true)),
        }
    }

    /// Botão da conta ou a barra dela. Devolve se foi pedido.
    fn botao(&mut self, ui: &mut egui::Ui, qual: Qual, nome: &str, dica: &str, pode: bool) -> bool {
        let demo = pode && self.fio.is_none() && self.pedir == Some(qual);
        if demo {
            self.pedir = None;
        }
        let mut pedido = demo;
        match &self.fio {
            Some(f) if f.qual == qual => {
                ui.horizontal(|ui| {
                    ui.add(egui::ProgressBar::new(f.ctl.fracao()).desired_width(160.).show_percentage());
                    if ui.button(tr("Cancelar")).on_hover_text(tr("Para a conta. O resultado anterior continua.")).clicked() {
                        f.ctl.cancelar();
                    }
                });
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
            }
            outro => {
                pedido |= ui.add_enabled(pode && outro.is_none(), egui::Button::new(tr(nome))).on_hover_text(tr(dica)).clicked();
            }
        }
        if let Some((q, t, erro)) = &self.aviso {
            if *q == qual {
                let cor = if *erro { crate::theme::st_warn() } else { crate::theme::st_ok() };
                ui.label(RichText::new(t).small().color(cor));
            }
        }
        pedido
    }

    /// Modelo pronto para a conta, ou a frase do que impede.
    fn modelo(ui: &mut egui::Ui, d: &Dados, h: Option<f64>) -> Option<Modelo> {
        let (Some(m), Some(h)) = (d.montado, h) else {
            fraco(ui, tr("Complete os passos 1 a 4 primeiro."));
            return None;
        };
        if !m.encostos.is_empty() {
            fraco(ui, tr("Há face que só encosta, e esta conta não vê o apoio que solta. Desmarque Só encosta para usar."));
            return None;
        }
        Some(Modelo { tamanho: h, ..m.modelo.clone() })
    }

    pub fn painel(&mut self, ui: &mut egui::Ui, e: &mut Estudo, d: &Dados, calculix: &mut String) {
        self.recolher(d.hash);
        let abrir = self.pedir;
        egui::CollapsingHeader::new(tr("Análises extras")).id_salt("sim_extras").open(abrir.map(|_| true)).show(ui, |ui| {
            let secao = |t: &str, q: Qual| egui::CollapsingHeader::new(tr(t)).id_salt(("sim_extra", t)).open(abrir.map(|a| a == q));
            secao("Flambagem", Qual::Flambagem).show(ui, |ui| self.painel_flambagem(ui, d));
            secao("Fadiga", Qual::Fadiga).show(ui, |ui| self.painel_fadiga(ui, e, d));
            secao("Forma mais leve", Qual::Forma).show(ui, |ui| self.painel_forma(ui, e, d));
            secao("CalculiX", Qual::Externo).show(ui, |ui| self.painel_externo(ui, d, calculix));
        });
    }

    fn painel_flambagem(&mut self, ui: &mut egui::Ui, d: &Dados) {
        fraco(ui, tr("Peça comprida ou fina, quando comprimida, pode entortar de lado de repente, muito antes de escoar."));
        let modelo = Self::modelo(ui, d, d.h);
        if self.botao(ui, Qual::Flambagem, "Calcular flambagem", "Acha por quanto a carga pode crescer até a peça entortar de lado. Demora mais que o cálculo de tensão.", modelo.is_some()) {
            if let Some(m) = modelo {
                self.comecar(ui.ctx(), Qual::Flambagem, d.hash, move |c| resolver_flambagem(&m, &[], 3, c).map(Pronto::Flambagem).map_err(|e| texto_do_erro(&e)));
            }
        }
        let Some(f) = self.flambagem.as_ref().filter(|f| f.hash == d.hash) else { return };
        let Some(primeiro) = f.valor.modos.first() else {
            ui.label(tr("Esta carga não leva a peça a flambar."));
            return;
        };
        let k = primeiro.fator;
        let cor = if k < 1. { crate::theme::st_err() } else { ui.visuals().text_color() };
        ui.label(RichText::new(format!("{} {} {}", tr("Flamba com"), n3(k), tr("vezes a carga do estudo"))).strong().color(cor));
        if k < 1. {
            ui.label(RichText::new(tr("A peça entorta antes de receber a carga inteira. Engrosse, encurte ou apoie no meio.")).small().color(crate::theme::st_err()));
        } else if d.rodada.is_some_and(|(r, esc)| esc > 0. && r.fator(esc) < k) {
            fraco(ui, tr("O material escoa antes disso: quem manda aqui é o fator de segurança."));
        }
        fraco(ui, tr("Vale para peça perfeita e carga centrada. Peça real flamba com menos: a folga vem da norma do seu produto."));
        ui.horizontal_wrapped(|ui| {
            for (i, m) in f.valor.modos.iter().enumerate() {
                let v = Ver::Modo(i);
                if ui.selectable_label(self.ver == v, format!("{} {}: {}×", tr("Modo"), i + 1, n3(m.fator))).on_hover_text(tr("Mostra no 3D para que lado a peça entorta. O tamanho do desenho não é real.")).clicked() {
                    self.ver = if self.ver == v { Ver::Nada } else { v };
                }
            }
            ui.checkbox(&mut self.animar, tr("Animar")).on_hover_text(tr("Vai e volta da peça parada à peça carregada."));
        });
    }

    fn painel_fadiga(&mut self, ui: &mut egui::Ui, e: &mut Estudo, d: &Dados) {
        fraco(ui, tr("Carga que vai e volta muitas vezes quebra a peça com tensão bem menor que o escoamento."));
        fraco(ui, tr("O Fenkra não traz curva pronta: ela muda com material, acabamento, solda e tamanho. Use a da norma ou do ensaio."));
        if self.pedir == Some(Qual::Fadiga) {
            self.pedir = None;
            self.ver = Ver::Dano;
        }
        let mut f = e.fadiga.clone().unwrap_or_default();
        ui.label(tr("Curva S-N")).on_hover_text(tr("Quantos ciclos o material aguenta em cada tensão alternada (metade da distância entre o máximo e o mínimo)."));
        let mut tirar = None;
        for (i, p) in f.curva.iter_mut().enumerate() {
            ui.push_id(("sn", i), |ui| {
                ui.horizontal(|ui| {
                    ui.add(dv(&mut p[0]).speed(1000.).range(0.0..=1e12).rotulo(tr("Ciclos")).dica(tr("Ciclos até a falha neste ponto da curva. Exemplo: 1000000.")));
                    ui.add(dv(&mut p[1]).speed(1.).range(0.0..=5000.).rotulo(tr("Amplitude")).suffix(" MPa").dica(tr("Tensão alternada neste ponto da curva, em MPa.")));
                    if ui.small_button("✕").on_hover_text(tr("Tirar o ponto")).clicked() {
                        tirar = Some(i);
                    }
                });
            });
        }
        if let Some(i) = tirar {
            f.curva.remove(i);
        }
        if ui.button(tr("+ Ponto")).on_hover_text(tr("Acrescenta um ponto à curva, dos poucos ciclos para os muitos.")).clicked() {
            f.curva.push([0., 0.]);
        }
        ui.checkbox(&mut f.limite, tr("Sem dano abaixo do último ponto")).on_hover_text(tr("Ligue só se a norma ou o ensaio garantir esse limite. Alumínio não tem."));
        let mut corrige = f.ruptura.is_some();
        ui.horizontal(|ui| {
            if ui.checkbox(&mut corrige, tr("Corrigir a tensão média")).on_hover_text(tr("Carga que só puxa, sem inverter, cansa mais. A correção de Goodman usa a tensão de ruptura do material.")).changed() {
                f.ruptura = corrige.then_some(0.);
            }
            if let Some(r) = &mut f.ruptura {
                ui.add(dv(r).speed(1.).range(0.0..=5000.).rotulo(tr("Ruptura")).suffix(" MPa").dica(tr("Tensão em que o material se rompe na tração, do certificado.")));
            }
        });
        ui.label(tr("Trechos de carga")).on_hover_text(tr("Uma repetição da vida da peça. 1 é a carga do estudo; −1, a mesma carga ao contrário; 0, sem carga."));
        let mut tirar = None;
        for (i, b) in f.blocos.iter_mut().enumerate() {
            ui.push_id(("bloco", i), |ui| {
                ui.horizontal(|ui| {
                    ui.add(dv(&mut b.minimo).speed(0.05).range(-100.0..=100.).rotulo(tr("De")).suffix("×").dica(tr("Menor carga do ciclo, em vezes a do estudo. Exemplo: 0 para liga e desliga.")));
                    ui.add(dv(&mut b.maximo).speed(0.05).range(-100.0..=100.).rotulo(tr("Até")).suffix("×").dica(tr("Maior carga do ciclo, em vezes a do estudo. Exemplo: 1.")));
                    ui.add(dv(&mut b.ciclos).speed(10.).range(0.0..=1e12).rotulo(tr("Ciclos")).dica(tr("Quantas vezes este trecho acontece em cada repetição.")));
                    if ui.small_button("✕").on_hover_text(tr("Tirar o trecho")).clicked() {
                        tirar = Some(i);
                    }
                });
            });
        }
        if let Some(i) = tirar {
            f.blocos.remove(i);
        }
        ui.horizontal(|ui| {
            if ui.button(tr("+ Trecho de carga")).on_hover_text(tr("Acrescenta outra carga à sequência; o dano dos trechos se soma.")).clicked() {
                f.blocos.push(BlocoFadiga { minimo: 0., maximo: 1., ciclos: 1. });
            }
            ui.add(dv(&mut f.repeticoes).speed(100.).range(1.0..=1e12).rotulo(tr("Repetições pedidas")).dica(tr("Quantas vezes a sequência inteira se repete na vida da peça. Exemplo: 250 dias × 10 anos = 2500.")));
        });
        if f != e.fadiga.clone().unwrap_or_default() {
            e.fadiga = Some(f.clone());
        }
        if f.curva.is_empty() {
            return;
        }
        let (curva, blocos) = curva_e_blocos(&f);
        if let Err(x) = fadiga::verificar(&curva, &blocos) {
            ui.label(RichText::new(format!("✖ {}", tr(texto_da_fadiga(x)))).small().color(crate::theme::st_err()));
            return;
        }
        let Some((r, _)) = d.rodada else {
            fraco(ui, tr("Use Calcular: a fadiga parte da tensão do estudo."));
            return;
        };
        let v = fadiga::avaliar(r.vm_max, &curva, &blocos);
        let ok = v.dano * f.repeticoes <= 1.;
        if v.acima {
            ui.label(RichText::new(tr("A tensão passa do começo da curva: ali não há dado, e o ponto conta como falha.")).strong().color(crate::theme::st_err()));
        } else {
            let cor = if ok { crate::theme::st_ok() } else { crate::theme::st_err() };
            ui.label(RichText::new(format!("{} {} {}", tr("Dura"), texto_ciclos(v.repeticoes()), tr("repetições no pior ponto"))).strong().color(cor));
            fraco(ui, format!("{}: {} %", tr("Dano depois das repetições pedidas"), n3((v.dano * f.repeticoes * 100.).min(1e9))));
        }
        let mut avisos = vec![];
        if v.abaixo {
            avisos.push("Parte da vida vem da última reta prolongada além dos pontos digitados.");
        }
        if v.media_ignorada {
            avisos.push("A carga não inverte por completo, e a tensão média ficou sem correção: a vida real pode ser menor.");
        }
        if r.pico_na_fixacao {
            avisos.push("O pior ponto está na borda da face presa, onde a tensão calculada exagera.");
        }
        for a in avisos {
            ui.label(RichText::new(format!("⚠ {}", crate::i18n::tr_msg(&a).to_string())).small().color(crate::theme::st_warn()));
        }
        fraco(ui, tr("Usa a tensão de von Mises, com a média sempre como tração, e soma o dano pela regra de Miner. A ordem dos trechos não entra na conta."));
        let mut liga = self.ver == Ver::Dano;
        if ui.checkbox(&mut liga, tr("Mostrar o dano no 3D")).on_hover_text(tr("Pinta a peça do dano zero ao dano 1, que é a falha.")).changed() {
            self.ver = if liga { Ver::Dano } else { Ver::Nada };
        }
        if liga {
            let pal = paradas(ui.visuals());
            legenda(ui, &pal, [0., 0.25, 0.5, 0.75, 1.].map(|v| if v == 1. { "≥ 1".to_string() } else { fmt(v) }));
        }
    }

    fn painel_forma(&mut self, ui: &mut egui::Ui, e: &mut Estudo, d: &Dados) {
        fraco(ui, tr("Tira material de onde ele trabalha pouco e deixa a peça o mais rígida possível com o volume que sobra."));
        experimental(ui, "a forma é um rascunho em blocos, sem limite de tensão nem de fabricação. Modele a peça por cima dela e calcule de novo.");
        let mut pct = e.volume_alvo.unwrap_or(VOLUME) * 100.;
        if ui.add(dv(&mut pct).speed(1.).range(5.0..=95.).rotulo(tr("Volume que fica")).suffix(" %").dica(tr("Parte da peça que sobra. As faces presas e as carregadas nunca somem. Exemplo: 40."))).changed() {
            e.volume_alvo = Some(pct / 100.);
        }
        let modelo = Self::modelo(ui, d, d.h_forma);
        if let (Some(m), Some(h)) = (&modelo, d.h) {
            if m.tamanho > h {
                fraco(ui, format!("{} {} mm.", tr("Esta conta se repete dezenas de vezes e usa elemento maior que o do estudo:"), fmt(m.tamanho)));
            }
        }
        if self.botao(ui, Qual::Forma, "Achar a forma", "Repete o cálculo até 40 vezes, mudando o material de lugar a cada volta. Você pode continuar trabalhando.", modelo.is_some()) {
            if let Some(m) = modelo {
                let p = Pedido { fracao: pct / 100., ..Default::default() };
                self.comecar(ui.ctx(), Qual::Forma, d.hash, move |c| otimizar(&m, &[], &p, c).map(Pronto::Forma).map_err(|e| texto_do_erro(&e)));
            }
        }
        let Some(f) = self.forma.as_ref().filter(|f| f.hash == d.hash) else { return };
        let t = &f.valor;
        ui.label(RichText::new(format!("{} {} % · {} {} %", tr("Volume"), n3(t.fracao * 100.), tr("rigidez"), n3(t.flex_inteira / t.flex_final.max(1e-300) * 100.))).strong()).on_hover_text(tr("Os dois em relação à peça inteira, contando o material de densidade parcial."));
        fraco(ui, format!("{}: {} % · {} {}", tr("Volume da malha gravada"), n3(t.fracao_malha * 100.), t.rodadas, tr("voltas")));
        if !t.estabilizou {
            ui.label(RichText::new(format!("⚠ {}", tr("A forma ainda mudava na última volta: use como ideia, não como medida."))).small().color(crate::theme::st_warn()));
        }
        if t.partes > 1 {
            ui.label(RichText::new(format!("⚠ {}", tr("A forma saiu em pedaços soltos: peça mais volume ou use elemento menor."))).small().color(crate::theme::st_warn()));
        }
        let mut liga = self.ver == Ver::Forma;
        ui.horizontal(|ui| {
            if ui.checkbox(&mut liga, tr("Mostrar no 3D")).on_hover_text(tr("Mostra a forma dentro do contorno da peça original.")).changed() {
                self.ver = if liga { Ver::Forma } else { Ver::Nada };
            }
            if ui.button(tr("Gravar STL")).on_hover_text(tr("Grava a forma como malha, para importar e modelar por cima.")).clicked() {
                if let Some(p) = crate::dialogo_dono::novo().add_filter("STL", &["stl"]).set_file_name("forma.stl").save_file() {
                    self.aviso = Some(match std::fs::write(&p, stl(&t.malha)) {
                        Ok(()) => (Qual::Forma, format!("{}: {}", tr("Gravado"), p.display()), false),
                        Err(x) => (Qual::Forma, format!("{}: {}: {x}", tr("Não foi possível gravar ou abrir"), p.display()), true),
                    });
                }
            }
        });
    }

    fn painel_externo(&mut self, ui: &mut egui::Ui, d: &Dados, calculix: &mut String) {
        fraco(ui, tr("Leva o mesmo estudo ao CalculiX, programa livre e separado, para comparar ou para calcular além do escoamento."));
        experimental(ui, "a ponte ainda não foi conferida com o programa instalado. A malha é em degraus: face curva ou inclinada sai aproximada, e a tensão junto dela não vale.");
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(calculix).desired_width(170.).hint_text(tr("vazio: procura no PATH"))).on_hover_text(tr("Programa ccx ou a pasta dele. Vazio, o Fenkra procura no PATH."));
            if ui.button(tr("Escolher…")).on_hover_text(tr("Escolhe o programa ccx no computador.")).clicked() {
                if let Some(p) = crate::dialogo_dono::novo().pick_file() {
                    *calculix = p.to_string_lossy().into();
                }
            }
            if ui.button("↻").on_hover_text(tr("Procurar de novo")).clicked() {
                self.achado = None;
            }
        });
        if self.achado.as_ref().is_none_or(|a| a.0 != *calculix) {
            self.achado = Some((calculix.clone(), externo::achar(calculix)));
        }
        let programa = self.achado.as_ref().and_then(|a| a.1.clone());
        match &programa {
            Some(p) => ui.label(RichText::new(format!("✔ {}", p.display())).small().color(crate::theme::st_ok())),
            None => ui.label(RichText::new(tr("CalculiX não encontrado neste computador. Dá para gravar o arquivo de entrada e calcular em outro.")).small().color(crate::theme::st_warn())),
        };
        ui.checkbox(&mut self.opcoes.plastico, tr("Deixar escoar")).on_hover_text(tr("Passado o escoamento, o material cede sem ficar mais forte. Mostra se a peça ainda segura a carga depois de começar a entortar."));
        ui.checkbox(&mut self.opcoes.grandes, tr("Deformação grande")).on_hover_text(tr("Calcula o equilíbrio na peça já deformada. Use em peça fina que se mexe muito."));
        let modelo = Self::modelo(ui, d, d.h);
        let o = self.opcoes;
        if ui.add_enabled(modelo.is_some() && self.fio.is_none(), egui::Button::new(tr("Gravar arquivo .inp"))).on_hover_text(tr("Grava a malha, o material, as fixações e as cargas no formato do CalculiX.")).clicked() {
            if let (Some(m), Some(p)) = (modelo.clone(), crate::dialogo_dono::novo().add_filter("CalculiX", &["inp"]).set_file_name("estudo.inp").save_file()) {
                self.comecar(ui.ctx(), Qual::Externo, d.hash, move |_| {
                    let e = externo::entrada(&m, &o).map_err(|e| texto_do_erro(&e))?;
                    std::fs::write(&p, &e.texto).map_err(|x| format!("{}: {}: {x}", tr("Não foi possível gravar ou abrir"), p.display()))?;
                    Ok(Pronto::Gravado(p))
                });
            }
        }
        if self.botao(ui, Qual::Externo, "Calcular no CalculiX", "Roda o programa em separado e traz deslocamentos, tensões e reações de volta.", modelo.is_some() && programa.is_some()) {
            if let (Some(m), Some(exe)) = (modelo, programa) {
                self.comecar(ui.ctx(), Qual::Externo, d.hash, move |c| {
                    static VEZ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                    let vez = VEZ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let pasta = std::env::temp_dir().join(format!("fenkra-calculix-{}-{vez}", std::process::id()));
                    let r = externo::entrada(&m, &o).map_err(ErroExterno::from).and_then(|e| externo::rodar(&exe, &pasta, &e, c));
                    let _ = std::fs::remove_dir_all(&pasta);
                    r.map(Pronto::Externo).map_err(|e| texto_externo(&e))
                });
            }
        }
        // demonstração sem o programa: só abre a seção
        if self.pedir == Some(Qual::Externo) {
            self.pedir = None;
        }
        let Some(f) = self.externo.as_ref().filter(|f| f.hash == d.hash) else { return };
        let r = &f.valor;
        egui::Grid::new("sim_ccx").num_columns(3).spacing([10., 2.]).striped(true).show(ui, |ui| {
            fraco(ui, "");
            fraco(ui, "CalculiX");
            fraco(ui, "Fenkra");
            ui.end_row();
            let nosso = d.rodada.map(|x| x.0);
            let mut l = |t: &str, u: &str, le: &dyn Fn(&Resultado) -> f64| {
                ui.label(tr(t));
                ui.label(format!("{} {u}", n3(le(r))));
                ui.label(nosso.map_or("—".to_string(), |x| format!("{} {u}", n3(le(x)))));
                ui.end_row();
            };
            l("Maior tensão", "MPa", &|r| r.vm_max);
            l("Longe do apoio", "MPa", &|r| r.vm_longe);
            l("Maior deslocamento", "mm", &|r| r.desloc_max);
            l("Diferença", "%", &|r| r.desequilibrio * 100.);
        });
        if r.erro_volume.abs() > 0.01 {
            ui.label(RichText::new(format!("⚠ {} {} %.", tr("Os degraus mudam o volume da peça em"), n3(r.erro_volume * 100.))).small().color(crate::theme::st_warn()));
        }
        let mut liga = self.ver == Ver::Externo;
        if ui.checkbox(&mut liga, tr("Mostrar no 3D")).on_hover_text(tr("Pinta a malha em degraus com a tensão que o CalculiX calculou.")).changed() {
            self.ver = if liga { Ver::Externo } else { Ver::Nada };
        }
        if liga {
            let pal = paradas(ui.visuals());
            legenda(ui, &pal, [0., 0.25, 0.5, 0.75, 1.].map(|k| format!("{}{}", n3(r.vm_max * k), if k == 1. { " MPa" } else { "" })));
        }
    }

    /// Escala do desenho do modo: a animação vai e volta em 2,4 s.
    fn balanco(&self, t: f64) -> f64 {
        if self.animar { (t * std::f64::consts::TAU / 2.4).sin() } else { 1. }
    }

    /// Põe a análise escolhida no lugar da peça. Só vale depois de `a_vista`.
    pub fn decorar(&self, rodada: Option<&Resultado>, estudo: &Estudo, v: &egui::Visuals, t: f64, s: &mut Scene) {
        let pal = paradas(v);
        let mut pintar = |r: &Resultado, esc: f64, x: &dyn Fn(usize) -> f32| {
            s.mesh.clear();
            s.indices.clear();
            for i in 0..r.pos.len() {
                let c = rampa(&pal, x(i));
                let pos = [0, 1, 2].map(|k| r.pos[i][k] + r.desloc[i][k] * esc as f32);
                s.mesh.push(MeshVertex { pos, nrm: r.nrm[i], col: [c[0], c[1], c[2], 1.], mat: [1., 0., 1., 0.] });
            }
            s.indices.extend(r.tri.iter().flatten());
        };
        match self.ver {
            Ver::Nada => {}
            Ver::Modo(i) => {
                if let Some(m) = self.flambagem.as_ref().and_then(|f| f.valor.modos.get(i)) {
                    pintar(&m.forma, escala_auto(&m.forma) * self.balanco(t), &|i| Vec3::from(m.forma.desloc[i]).length());
                }
            }
            Ver::Externo => {
                if let Some(f) = &self.externo {
                    pintar(&f.valor, escala_auto(&f.valor), &|i| f.valor.vm[i] / f.valor.vm_max.max(1e-12) as f32);
                }
            }
            Ver::Dano => {
                if let (Some(r), Some((c, b, n))) = (rodada, dados_da_fadiga(estudo)) {
                    pintar(r, 0., &|i| (fadiga::avaliar(f64::from(r.vm[i]), &c, &b).dano * n).min(1.) as f32);
                }
            }
            Ver::Forma => {
                if let Some(f) = &self.forma {
                    let c = crate::theme::accent(v);
                    let col = [c.r() as f32 / 255., c.g() as f32 / 255., c.b() as f32 / 255., 1.];
                    let m = &f.valor.malha;
                    s.mesh.clear();
                    s.indices.clear();
                    for t in 0..m.tri.len() {
                        let p = m.pontos(t).map(|p| Vec3::from(p.map(|v| v as f32)));
                        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
                        for q in p {
                            s.indices.push(s.mesh.len() as u32);
                            s.mesh.push(MeshVertex { pos: q.into(), nrm: n.into(), col, mat: [1., 0., 1., 0.] });
                        }
                    }
                }
            }
        }
    }

    /// Etiqueta do ponto que interessa. Só vale depois de `a_vista`.
    pub fn overlay(&self, ui: &egui::Ui, p: &egui::Painter, rect: Rect, cam: &Camera, rodada: Option<&Resultado>) {
        let cor = crate::theme::accent(ui.visuals());
        let marcar = |q: Vec3, t: &str| {
            if let Some(at) = cam.project(rect, q) {
                balao(p, ui, at, t, cor);
            }
        };
        let ponto = |x: [f64; 3]| Vec3::from(x.map(|v| v as f32));
        match self.ver {
            Ver::Modo(i) => {
                if let Some(m) = self.flambagem.as_ref().and_then(|f| f.valor.modos.get(i)) {
                    let r = &m.forma;
                    let maior = (0..r.pos.len()).max_by(|a, b| Vec3::from(r.desloc[*a]).length().total_cmp(&Vec3::from(r.desloc[*b]).length()));
                    if let Some(k) = maior {
                        let esc = escala_auto(r) * self.balanco(ui.input(|i| i.time));
                        marcar(Vec3::from(r.pos[k]) + Vec3::from(r.desloc[k]) * esc as f32, &format!("{} {}: {}×", tr("Modo"), i + 1, n3(m.fator)));
                    }
                }
            }
            Ver::Externo => {
                if let Some(f) = &self.externo {
                    marcar(ponto(f.valor.onde_vm), &format!("CalculiX, {} {} MPa", tr("máx."), n3(f.valor.vm_max)));
                }
            }
            Ver::Dano => {
                if let Some(r) = rodada {
                    marcar(ponto(r.onde_vm), tr("pior ponto"));
                }
            }
            Ver::Nada | Ver::Forma => {}
        }
    }
}

/// Curva, trechos e repetições de um estudo com a fadiga completa.
fn dados_da_fadiga(e: &Estudo) -> Option<(Curva, Vec<Bloco>, f64)> {
    let f = e.fadiga.as_ref()?;
    let (c, b) = curva_e_blocos(f);
    fadiga::verificar(&c, &b).is_ok().then_some((c, b, f.repeticoes))
}

fn stl(m: &MalhaFechada) -> Vec<u8> {
    use fenkra_malha::cena::{Cena, Malha, No};
    let malha = Malha { nome: "forma".into(), pos: m.pos.clone(), tris: m.tri.clone(), ..Default::default() };
    let no = No { malhas: vec![0], ..No::novo("forma") };
    fenkra_malha::stl::gravar(&Cena { malhas: vec![malha], nos: vec![no], raizes: vec![0], ..Default::default() }, true, 1.)
}

#[cfg(test)]
mod testes {
    use super::*;
    use fenkra_simulacao::validacao::{caixa, ACO};
    use fenkra_simulacao::Carga;

    #[test]
    fn ciclos_legiveis() {
        let p = |v| texto_ciclos(v).replace(',', ".");
        assert_eq!(p(24.02), "24");
        assert_eq!(p(31_622.8), "31622");
        assert_eq!(p(2.5e7), "2.5 · 10^7");
        assert_eq!(texto_ciclos(f64::INFINITY), tr("sem fim"));
    }

    /// 12 triângulos: 80 bytes de título, 4 de contagem e 50 por triângulo.
    #[test]
    fn stl_da_forma_tem_todos_os_triangulos() {
        let b = stl(&caixa(10., 20., 30.));
        assert_eq!(b.len(), 84 + 12 * 50);
        assert_eq!(u32::from_le_bytes([b[80], b[81], b[82], b[83]]), 12);
    }

    /// Dano pronto só aparece com a curva completa e o resultado em dia.
    #[test]
    fn dano_so_aparece_com_curva_e_resultado() {
        let mut e = Estudo::default();
        let a = Avancada { ver: Ver::Dano, ..Default::default() };
        assert!(!a.a_vista(1, true, &e));
        e.fadiga = Some(FadigaEstudo { curva: vec![[1e3, 400.], [1e6, 100.]], ..Default::default() });
        assert!(a.a_vista(1, true, &e) && !a.a_vista(1, false, &e));
        assert!(!Avancada { ver: Ver::Modo(0), ..Default::default() }.a_vista(1, true, &e));
    }

    /// A conta termina no fio dela e o resultado só vale para o modelo com que foi feita.
    #[test]
    fn flambagem_no_fio_e_modelo_que_muda() {
        let ctx = egui::Context::default();
        let m = Modelo { malha: caixa(100., 10., 10.), material: ACO, fixas: vec![0], cargas: vec![Carga::Forca { faces: vec![1], vetor: [-1000., 0., 0.] }], tamanho: 10. };
        let mut a = Avancada::default();
        let e = Estudo::default();
        let m2 = m.clone();
        a.comecar(&ctx, Qual::Flambagem, 7, move |c| resolver_flambagem(&m2, &[], 1, c).map(Pronto::Flambagem).map_err(|e| e.to_string()));
        let t = std::time::Instant::now();
        while a.fio.is_some() && t.elapsed().as_secs() < 300 {
            a.recolher(7);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(a.a_vista(7, false, &e), "{:?}", a.aviso);
        assert!(!a.a_vista(8, false, &e));
        a.comecar(&ctx, Qual::Flambagem, 7, move |c| resolver_flambagem(&m, &[], 1, c).map(Pronto::Flambagem).map_err(|e| e.to_string()));
        a.recolher(8);
        assert!(a.fio.is_none() && a.aviso.as_ref().is_some_and(|x| x.2));
    }

    /// Fadiga e volume entram no desfazer da peça.
    #[test]
    fn fadiga_desfaz_e_refaz() {
        let mut d = crate::simulacao::suporte();
        d.estudos.push(Estudo::default());
        let antes = d.clone();
        d.estudos[0].fadiga = Some(FadigaEstudo::default());
        d.estudos[0].volume_alvo = Some(0.3);
        let mut h = crate::historico::Historico::new(64);
        h.registrar(antes, &d);
        let (volta, _) = h.desfazer(d.clone()).unwrap();
        assert!(volta.estudos[0].fadiga.is_none() && volta.estudos[0].volume_alvo.is_none());
        let (de_novo, _) = h.refazer(volta).unwrap();
        assert_eq!(de_novo.estudos[0], d.estudos[0]);
    }

    /// Toda frase escolhida em tempo de execução tem inglês.
    #[test]
    fn frases_tem_traducao() {
        use fadiga::Erro::*;
        for e in [PoucosPontos, PontoInvalido, ForaDeOrdem, RupturaBaixa, SemBloco, BlocoInvalido] {
            assert!(crate::i18n::tem_traducao(texto_da_fadiga(e)), "{e:?}");
        }
        // textos passados a funções que chamam `tr`: seção, botão, aviso
        let f = include_str!("simulacao_avancada.rs").split("#[cfg(test)]").next().unwrap();
        for inicio in ["secao(\"", "avisos.push(\"", "experimental(ui, \""] {
            for trecho in f.split(inicio).skip(1) {
                let t = trecho.split('"').next().unwrap();
                assert!(t == "CalculiX" || crate::i18n::tem_traducao(t), "{t}");
            }
        }
        for trecho in f.split("self.botao(").skip(1) {
            for t in trecho.split('"').skip(1).step_by(2).take(2) {
                assert!(crate::i18n::tem_traducao(t), "{t}");
            }
        }
    }
}
