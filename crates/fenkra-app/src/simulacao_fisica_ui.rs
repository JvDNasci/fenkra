// SPDX-License-Identifier: LGPL-2.1-or-later
//! Vibração e calor na bancada Simulação (B194, ADR 0133): duas seções do painel do estudo, que usam a
//! mesma peça, o mesmo material, as mesmas fixações e o mesmo elemento do cálculo de tensão.
//!
//! O estudo de calor fica na peça (`Estudo::termico`); os resultados ficam na sessão, amarrados à
//! identidade do que os gerou, e somem do 3D quando a peça ou o estudo muda.

use crate::app::fmt;
use crate::i18n::tr;
use crate::render::{MeshVertex, Scene};
use crate::simulacao_ui::{fraco, legenda, n3};
use crate::sup_analise::{paradas, rampa};
use crate::ui_ext::dv;
use eframe::egui::{self, RichText};
use fenkra_core::estudo::{Estudo, FaceEstudo};
use fenkra_core::estudo_fisica::{CondicaoTermica, EstudoTermico, TipoTermico};
use fenkra_simulacao::modal::{self, ResultadoModal};
use fenkra_simulacao::termica::{self, Campo, Dilatacao, ModeloTermico, ResultadoTermico, Termica};
use fenkra_simulacao::{Controle, ErroSim, Modelo, Resultado};
use fenkra_solidos::BodyResult;
use std::hash::{Hash, Hasher};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::Instant;

/// Modos calculados quando a pessoa não escolhe.
const MODOS: u8 = 6;

/// Condutividade em W/(m·K) e dilatação em µm/(m·K) perto de 20 °C, só dos materiais com fonte registrada em
/// `docs/arquitetura/procedencia.md`. São sugestões: a pessoa confirma no certificado.
const SUGESTOES: [(&str, f64, f64); 4] = [("Aço 1020", 52., 12.), ("Aço inox 304", 15., 16.), ("Aço inox 316", 15., 16.), ("Alumínio 6061", 166., 23.6)];

/// O que a seção precisa saber da peça de agora.
pub(crate) struct Dados<'a> {
    pub modelo: &'a Modelo,
    pub hash_corpo: u64,
    /// lado do elemento (mm); `None` enquanto a peça é medida
    pub tamanho: Option<f64>,
    /// uma face de fixação sumiu da peça
    pub fixacao_perdida: bool,
    /// há face que só encosta: o apoio que solta não entra nestas contas
    pub encosta: bool,
    pub material: &'a str,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Ver {
    #[default]
    Nada,
    Modo(usize),
    Temperatura,
    Tensao,
}

type Termico = (ResultadoTermico, Option<Resultado>);

enum Conta {
    Modal(Result<ResultadoModal, ErroSim>),
    Calor(Result<Termico, ErroSim>),
}

struct Rodando {
    ctl: Controle,
    rx: Receiver<Conta>,
    hash: u64,
    inicio: Instant,
    calor: bool,
}

#[derive(Default)]
pub(crate) struct Fisica {
    rodando: Option<Rodando>,
    modal: Option<(u64, ResultadoModal)>,
    calor: Option<(u64, Termico)>,
    /// identidade do que está na tela agora: modos e calor
    agora: [u64; 2],
    erros: [Option<String>; 2],
    ver: Ver,
    /// acabou de ligar um resultado: o da tensão sai da frente
    pub ligou: bool,
    /// as faces selecionadas já entraram numa condição
    pub usou_faces: bool,
    /// sem animação, por escolha da pessoa
    pub parado: bool,
    /// abre a seção e calcula sozinho: 1 = modos, 2 = calor (demonstração)
    pub demo: u8,
    abrir: [bool; 2],
}

fn hash_de(f: impl FnOnce(&mut std::collections::hash_map::DefaultHasher)) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    f(&mut h);
    h.finish()
}

fn aviso(ui: &mut egui::Ui, t: impl std::fmt::Display) {
    ui.label(RichText::new(format!("⚠ {}", crate::i18n::tr_msg(&t.to_string()))).small().color(crate::theme::st_warn()));
}

fn texto_do_erro(e: &ErroSim) -> String {
    match e {
        ErroSim::Incompleto(x) => format!("{} {}.", tr("Falta informar:"), tr(x)),
        e => crate::simulacao_ui::texto_do_erro(e),
    }
}

/// Faces de uma condição no corpo de agora; `None` se alguma sumiu ou se não há nenhuma.
fn faces(b: &BodyResult, c: &CondicaoTermica) -> Option<Vec<u32>> {
    let mut v = c.faces.iter().map(|f| crate::simulacao::achar_face(b, f).map(|j| j as u32)).collect::<Option<Vec<u32>>>()?;
    v.sort_unstable();
    v.dedup();
    (!v.is_empty()).then_some(v)
}

/// As condições do estudo nas faces da peça, ou o nome da que está incompleta.
pub(crate) fn condicoes(b: &BodyResult, e: &EstudoTermico) -> Result<Vec<Termica>, String> {
    e.condicoes
        .iter()
        .map(|c| {
            let faces = faces(b, c).ok_or_else(|| c.nome.clone())?;
            Ok(match c.tipo {
                TipoTermico::Temperatura { valor } => Termica::Temperatura { faces, valor },
                TipoTermico::Calor { watts } => Termica::Calor { faces, watts },
                TipoTermico::Conveccao { h, .. } if h <= 0. => return Err(c.nome.clone()),
                TipoTermico::Conveccao { h, ambiente } => Termica::Conveccao { faces, h, ambiente },
            })
        })
        .collect()
}

fn chave_base(d: &Dados) -> u64 {
    let m = &d.modelo.material;
    hash_de(|h| {
        d.hash_corpo.hash(h);
        [m.e.unwrap_or(0.), m.nu, m.densidade, d.tamanho.unwrap_or(0.)].map(f64::to_bits).hash(h);
        (&d.modelo.fixas, d.encosta).hash(h);
    })
}

/// Estudo de calor novo: propriedades sugeridas para o material, se houver fonte para ele.
pub(crate) fn novo(material: &str) -> EstudoTermico {
    let s = SUGESTOES.iter().find(|s| s.0 == material);
    EstudoTermico { condutividade: s.map_or(0., |s| s.1), dilatacao: s.map_or(0., |s| s.2), ..Default::default() }
}

/// Calor do exemplo: 100 °C na face da parede e ar parado nas outras faces planas.
pub(crate) fn exemplo(b: &BodyResult, material: &str) -> EstudoTermico {
    let mut e = novo(material);
    let planas: Vec<(FaceEstudo, bool)> = b.mesh.face_info.iter().enumerate().filter(|(_, f)| f.kind == 0).map(|(j, f)| (FaceEstudo { ponto: f.point, chave: b.face_key(j) }, f.dir[0] < -0.99)).collect();
    let de = |parede: bool| planas.iter().filter(|p| p.1 == parede).map(|p| p.0).collect::<Vec<_>>();
    e.condicoes = vec![
        CondicaoTermica { nome: format!("{} 1", tr("Temperatura")), tipo: TipoTermico::Temperatura { valor: 100. }, faces: de(true) },
        CondicaoTermica { nome: format!("{} 1", tr("Ar ou líquido")), tipo: TipoTermico::Conveccao { h: 10., ambiente: 20. }, faces: de(false) },
    ];
    e
}

/// Uma linha da lista de condições. Devolve se é para tirar.
fn linha_da_condicao(ui: &mut egui::Ui, c: &mut CondicaoTermica, boa: bool, clicadas: &[FaceEstudo], usou: &mut bool) -> bool {
    let mut tirar = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(&c.nome).color(if boa { ui.visuals().text_color() } else { crate::theme::st_err() }));
        fraco(ui, format!("{} {}", c.faces.len(), tr("face(s)")));
        if ui.add_enabled(!clicadas.is_empty(), egui::Button::new(tr("Usar faces selecionadas")).small()).on_hover_text(tr("Troca as faces desta condição pelas que estão selecionadas no 3D.")).clicked() {
            c.faces = clicadas.to_vec();
            *usou = true;
        }
        tirar = ui.small_button("✕").on_hover_text(tr("Tirar do estudo")).clicked();
    });
    ui.horizontal(|ui| match &mut c.tipo {
        TipoTermico::Temperatura { valor } => {
            ui.add(dv(valor).speed(1.).range(-273.0..=3000.).rotulo(tr("Temperatura")).suffix(" °C").dica(tr("A face fica sempre nesta temperatura. Exemplo: 100 para água fervendo do outro lado.")));
        }
        TipoTermico::Calor { watts } => {
            ui.add(dv(watts).speed(1.).range(-1e7..=1e7).rotulo(tr("Calor")).suffix(" W").dica(tr("Calor total que entra pelas faces; negativo sai. Exemplo: 60 W é uma lâmpada antiga.")));
        }
        TipoTermico::Conveccao { h, ambiente } => {
            ui.add(dv(h).speed(1.).range(0.0..=1e6).rotulo(tr("Troca")).suffix(" W/(m²·K)").dica(tr("Quanto o ar ou o líquido tira de calor de cada m² por grau. Muda muito com o vento e o fluido: use o valor da sua norma ou de um ensaio.")));
            ui.add(dv(ambiente).speed(1.).range(-273.0..=3000.).rotulo(tr("Temperatura do fluido")).suffix(" °C").dica(tr("Temperatura do ar ou do líquido longe da peça. Exemplo: 25.")));
        }
    });
    if matches!(c.tipo, TipoTermico::Conveccao { h, .. } if h <= 0.) {
        aviso(ui, tr("Digite a troca de calor com o fluido."));
    }
    if !boa {
        ui.label(RichText::new(format!("✖ {}", tr("Selecione faces no 3D e use Usar faces selecionadas. As anteriores não existem mais ou nenhuma foi escolhida."))).small().color(crate::theme::st_err()));
    }
    tirar
}

impl Fisica {
    pub fn mostrando(&self) -> bool {
        match self.ver {
            Ver::Nada => false,
            Ver::Modo(i) => self.modal.as_ref().is_some_and(|m| m.0 == self.agora[0] && i < m.1.modos.len()),
            Ver::Temperatura => self.calor.as_ref().is_some_and(|c| c.0 == self.agora[1]),
            Ver::Tensao => self.calor.as_ref().is_some_and(|c| c.0 == self.agora[1] && c.1 .1.is_some()),
        }
    }

    /// A cena muda sozinha: o modo balança.
    pub fn anima(&self) -> bool {
        !self.parado && matches!(self.ver, Ver::Modo(_)) && self.mostrando()
    }

    pub fn esconder(&mut self) {
        self.ver = Ver::Nada;
    }

    /// Muda quando o 3D precisa ser refeito.
    pub fn foto(&self) -> u64 {
        hash_de(|h| (format!("{:?}", self.ver), self.mostrando()).hash(h))
    }

    /// Para o que estiver rodando (painel fechado ou outra peça).
    pub fn parar(&mut self) {
        if let Some(r) = self.rodando.take() {
            r.ctl.cancelar();
        }
    }

    /// Estado de outra peça: para a conta e guarda só o pedido da demonstração.
    pub fn renovada(&mut self) -> Fisica {
        self.parar();
        Fisica { demo: self.demo, ..Default::default() }
    }

    fn iniciar(&mut self, ctx: &egui::Context, calor: bool, conta: impl FnOnce(&Controle) -> Conta + Send + 'static) {
        let ctl = Controle::default();
        let (tx, rx) = channel();
        let (c, ctx) = (ctl.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(conta(&c));
            ctx.request_repaint();
        });
        let k = usize::from(calor);
        self.erros[k] = None;
        self.rodando = Some(Rodando { ctl, rx, hash: self.agora[k], inicio: Instant::now(), calor });
    }

    fn recolher(&mut self) {
        let Some(r) = &self.rodando else { return };
        let k = usize::from(r.calor);
        if r.hash != self.agora[k] {
            self.erros[k] = Some(tr("A peça ou o estudo mudou durante o cálculo, e ele foi cancelado.").into());
            return self.parar();
        }
        let conta = match r.rx.try_recv() {
            Ok(c) => c,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.erros[k] = Some(tr("o cálculo parou sem responder").into());
                self.rodando = None;
                return;
            }
        };
        let hash = r.hash;
        self.rodando = None;
        let erro = match conta {
            Conta::Modal(Ok(m)) => {
                self.ver = if m.modos.is_empty() { Ver::Nada } else { Ver::Modo(0) };
                self.modal = Some((hash, m));
                None
            }
            Conta::Calor(Ok(c)) => {
                self.ver = Ver::Temperatura;
                self.calor = Some((hash, c));
                None
            }
            Conta::Modal(Err(e)) | Conta::Calor(Err(e)) => Some(texto_do_erro(&e)),
        };
        self.ligou = erro.is_none();
        self.erros[k] = erro;
    }

    /// Identidade do que está na tela e o que o fio terminou. Chamado a cada quadro, com o painel recolhido
    /// ou não.
    pub fn atualizar(&mut self, e: Option<&Estudo>, d: Option<&Dados>) {
        self.agora = match (e, d) {
            (Some(e), Some(d)) => {
                let base = chave_base(d);
                [hash_de(|h| (base, e.modos.unwrap_or(MODOS)).hash(h)), hash_de(|h| (base, format!("{:?}", e.termico)).hash(h))]
            }
            // sem peça montada nada combina com nenhum resultado
            _ => [0; 2],
        };
        self.recolher();
    }

    /// As duas seções. `clicadas` são as faces selecionadas no 3D que são do corpo do estudo.
    pub fn painel(&mut self, ui: &mut egui::Ui, e: &mut Estudo, d: Option<Dados>, corpo: Option<&BodyResult>, clicadas: &[FaceEstudo]) {
        let (Some(d), Some(b)) = (d, corpo) else { return };
        match self.demo {
            1 => self.abrir[0] = true,
            2 => self.abrir[1] = true,
            _ => {}
        }
        let abrir = std::mem::take(&mut self.abrir).map(|a| a.then_some(true));
        egui::CollapsingHeader::new(tr("Vibração")).id_salt("sim_modos").open(abrir[0]).show(ui, |ui| self.secao_modos(ui, e, &d));
        egui::CollapsingHeader::new(tr("Calor")).id_salt("sim_calor").open(abrir[1]).show(ui, |ui| self.secao_calor(ui, e, &d, b, clicadas));
        if self.rodando.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
        }
    }

    /// Botão de calcular ou o andamento. Devolve se foi pedido.
    fn botao(&mut self, ui: &mut egui::Ui, calor: bool, pronto: bool, dica: &str) -> bool {
        let mut pediu = false;
        let k = usize::from(calor);
        match &self.rodando {
            Some(r) if r.calor == calor => {
                ui.horizontal(|ui| {
                    ui.add(egui::ProgressBar::new(r.ctl.fracao()).desired_width(140.).show_percentage());
                    ui.label(format!("{:.0} s", r.inicio.elapsed().as_secs_f32()));
                    if ui.button(tr("Cancelar")).on_hover_text(tr("Para a conta. O resultado anterior continua.")).clicked() {
                        r.ctl.cancelar();
                    }
                });
            }
            r => {
                let texto = tr(if calor { "Calcular temperatura" } else { "Calcular frequências" });
                pediu = ui.add_enabled(pronto && r.is_none(), egui::Button::new(texto)).on_hover_text(dica).clicked();
                if pronto && r.is_none() && self.demo == k as u8 + 1 {
                    self.demo = 0;
                    pediu = true;
                }
            }
        }
        if let Some(m) = &self.erros[k] {
            aviso(ui, m);
        }
        pediu
    }

    fn escolher(&mut self, ui: &mut egui::Ui, v: Ver, texto: String, dica: &str) {
        if ui.selectable_label(self.ver == v, texto).on_hover_text(dica).clicked() {
            self.ver = if self.ver == v { Ver::Nada } else { v };
            self.ligou = self.ver != Ver::Nada;
        }
    }

    fn secao_modos(&mut self, ui: &mut egui::Ui, e: &mut Estudo, d: &Dados) {
        fraco(ui, tr("As frequências em que a peça balança sozinha. Motor ou vento batendo numa delas faz a peça vibrar cada vez mais."));
        let mut n = e.modos.unwrap_or(MODOS);
        if ui.add(dv(&mut n).speed(0.1).range(1..=modal::MAX_MODOS as u8).rotulo(tr("Modos")).dica(tr("Quantas frequências procurar, da mais baixa para a mais alta. Exemplo: 6."))).changed() {
            e.modos = Some(n);
        }
        if d.modelo.fixas.is_empty() && !d.encosta {
            fraco(ui, tr("Sem fixação, a peça é calculada solta, como pendurada por um fio."));
        }
        if d.fixacao_perdida {
            aviso(ui, tr("Uma fixação está incompleta: acerte o passo 2 antes."));
        }
        if d.encosta {
            fraco(ui, tr("Há face que só encosta, e esta conta não vê o apoio que solta. Desmarque Só encosta para usar."));
        }
        let m = &d.modelo.material;
        let falta = m.e.is_none() || m.densidade <= 0.;
        if falta {
            aviso(ui, tr("O material precisa de módulo de elasticidade e de densidade."));
        }
        if let (true, Some(h)) = (self.botao(ui, false, d.tamanho.is_some() && !falta && !d.fixacao_perdida && !d.encosta, tr("Usa o material, as fixações e o elemento do estudo. As cargas não entram.")), d.tamanho) {
            let modelo = Modelo { tamanho: h, cargas: vec![], ..d.modelo.clone() };
            self.iniciar(ui.ctx(), false, move |c| Conta::Modal(modal::modos(&modelo, &[], usize::from(n), c)));
        }
        let Some((hash, r)) = self.modal.take() else { return };
        let em_dia = hash == self.agora[0];
        if !em_dia {
            aviso(ui, tr("Desatualizado: a peça ou o estudo mudou. Calcule de novo."));
        }
        ui.horizontal_wrapped(|ui| {
            for (i, m) in r.modos.iter().enumerate() {
                let t = format!("{}: {} Hz", i + 1, n3(m.hertz));
                if em_dia {
                    self.escolher(ui, Ver::Modo(i), t, tr("Mostra no 3D como a peça se mexe nesta frequência. O tamanho do movimento é só para ver."));
                } else {
                    fraco(ui, t);
                }
            }
        });
        if r.rigidos > 0 {
            fraco(ui, format!("{} {}", r.rigidos, tr("movimento(s) livre(s), sem deformar, ficaram fora da lista: a peça não está presa neles.")));
        }
        fraco(ui, format!("{} {} kg · {} {} · {} mm · {} s", tr("massa"), n3(r.massa), r.elementos, tr("elementos"), n3(r.lado_max), n3(r.segundos)));
        fraco(ui, tr("Conta sem amortecimento e sem as peças vizinhas. Fuja da frequência do motor com folga."));
        self.modal = Some((hash, r));
    }

    fn secao_calor(&mut self, ui: &mut egui::Ui, e: &mut Estudo, d: &Dados, b: &BodyResult, clicadas: &[FaceEstudo]) {
        fraco(ui, tr("A temperatura da peça depois que ela para de mudar, e a tensão que a dilatação causa."));
        let Some(t) = &mut e.termico else {
            if ui.button(tr("Começar")).on_hover_text(tr("Cria o estudo de calor desta peça.")).clicked() {
                e.termico = Some(novo(d.material));
            }
            return;
        };
        ui.horizontal_wrapped(|ui| {
            ui.add(dv(&mut t.condutividade).speed(1.).range(0.0..=5000.).rotulo(tr("Condutividade")).suffix(" W/(m·K)").dica(tr("Quanto o material deixa o calor passar. Veja no certificado do fornecedor. Exemplo: aço inox 304, perto de 15.")));
            ui.add(dv(&mut t.dilatacao).speed(0.1).range(0.0..=500.).rotulo(tr("Dilatação")).suffix(" µm/(m·K)").dica(tr("Quanto 1 m cresce por grau, em milésimos de mm. Exemplo: aço carbono, perto de 12.")));
            ui.add(dv(&mut t.referencia).speed(1.).range(-273.0..=3000.).rotulo(tr("Montada a")).suffix(" °C").dica(tr("Temperatura em que a peça foi presa, sem tensão. Exemplo: 20.")));
        });
        if SUGESTOES.iter().any(|s| s.0 == d.material && s.1 == t.condutividade && s.2 == t.dilatacao) {
            fraco(ui, tr("Valores sugeridos para o material da peça. Confira no certificado."));
        }
        let mut tirar = None;
        for (i, c) in t.condicoes.iter_mut().enumerate() {
            let boa = faces(b, c).is_some();
            ui.push_id(("sim_termica", i), |ui| {
                if linha_da_condicao(ui, c, boa, clicadas, &mut self.usou_faces) {
                    tirar = Some(i);
                }
            });
        }
        if let Some(i) = tirar {
            t.condicoes.remove(i);
        }
        ui.horizontal_wrapped(|ui| {
            for (nome, botao, dica, tipo) in [
                ("Temperatura", "+ Temperatura", "Faces numa temperatura conhecida. Selecione as faces no 3D antes.", TipoTermico::Temperatura { valor: 100. }),
                ("Calor", "+ Calor", "Calor que entra, em watts. Selecione as faces no 3D antes.", TipoTermico::Calor { watts: 10. }),
                ("Ar ou líquido", "+ Ar ou líquido", "Faces que trocam calor com um fluido. Selecione as faces no 3D antes.", TipoTermico::Conveccao { h: 0., ambiente: 20. }),
            ] {
                if ui.button(tr(botao)).on_hover_text(tr(dica)).clicked() {
                    let nome = (1..).map(|k| format!("{} {k}", tr(nome))).find(|n| !t.condicoes.iter().any(|c| &c.nome == n)).unwrap_or_default();
                    t.condicoes.push(CondicaoTermica { nome, tipo, faces: clicadas.to_vec() });
                    self.usou_faces |= !clicadas.is_empty();
                }
            }
        });
        fraco(ui, tr("Face sem condição não troca calor."));
        let prontas = condicoes(b, t);
        // sem fixação não há tensão a calcular: a peça cresce livre
        let com_tensao = !d.modelo.fixas.is_empty() && d.modelo.material.e.is_some() && t.dilatacao > 0. && !d.fixacao_perdida && !d.encosta;
        if d.encosta {
            fraco(ui, tr("Só a temperatura: a tensão não vê a face que só encosta. Desmarque Só encosta para calcular a tensão."));
        } else if !com_tensao {
            fraco(ui, tr("Só a temperatura: para a tensão, prenda a peça no passo 2 e informe a dilatação e o módulo de elasticidade."));
        }
        let (condutividade, dil) = (t.condutividade, Dilatacao { coeficiente: t.dilatacao * 1e-6, referencia: t.referencia });
        let nomes: Vec<String> = t.condicoes.iter().map(|c| c.nome.clone()).collect();
        let pronto = d.tamanho.is_some() && prontas.as_ref().is_ok_and(|c| !c.is_empty());
        if let (true, Some(h), Ok(condicoes)) = (self.botao(ui, true, pronto, tr("Usa o elemento e as fixações do estudo. As cargas do passo 3 não entram.")), d.tamanho, prontas) {
            let modelo = Modelo { tamanho: h, cargas: vec![], ..d.modelo.clone() };
            self.iniciar(ui.ctx(), true, move |c| {
                Conta::Calor(if com_tensao {
                    termica::tensao_termica(&modelo, &[], &Campo::Conduzido { condutividade, condicoes }, dil, c)
                        .and_then(|(t, r)| t.map(|t| (t, Some(r))).ok_or_else(|| ErroSim::Incompleto("temperatura".into())))
                } else {
                    termica::conduzir(&ModeloTermico { malha: modelo.malha, condutividade, condicoes, tamanho: h }, c).map(|t| (t, None))
                })
            });
        }
        let Some((hash, (r, tensao))) = self.calor.take() else { return };
        let em_dia = hash == self.agora[1];
        if !em_dia {
            aviso(ui, tr("Desatualizado: a peça ou o estudo mudou. Calcule de novo."));
        }
        ui.horizontal_wrapped(|ui| {
            let (a, z) = (format!("{} {} – {} °C", tr("Temperatura"), n3(r.min), n3(r.max)), tensao.as_ref().map(|s| format!("{} {} MPa", tr("Tensão térmica até"), n3(s.vm_max))));
            if em_dia {
                self.escolher(ui, Ver::Temperatura, a, tr("Pinta a peça pela temperatura."));
                if let Some(z) = z {
                    self.escolher(ui, Ver::Tensao, z, tr("Pinta a peça pela tensão de von Mises que a dilatação causa, sem as cargas."));
                }
            } else {
                fraco(ui, a);
                z.into_iter().for_each(|z| fraco(ui, z));
            }
        });
        if em_dia {
            for (n, w) in nomes.iter().zip(&r.calor) {
                fraco(ui, format!("{n}: {} {} W", tr(if *w >= 0. { "entra" } else { "sai" }), n3(w.abs())));
            }
        }
        if r.desequilibrio > 0.01 {
            aviso(ui, format!("{} {} %.", tr("O calor que entra e o que sai não fecham: diferença de"), n3(r.desequilibrio * 100.)));
        }
        if let Some(s) = &tensao {
            fraco(ui, format!("{} {} mm", tr("Maior deslocamento"), n3(s.desloc_max)));
            if s.pico_na_fixacao {
                aviso(ui, tr("A maior tensão está na borda da face presa. Ali a conta exagera, e cresce sem parar com elementos menores."));
            }
        }
        if em_dia && matches!(self.ver, Ver::Temperatura | Ver::Tensao) {
            let ([a, z], u) = match (self.ver, &tensao) {
                (Ver::Tensao, Some(s)) => ([0., s.vm_max], "MPa"),
                _ => ([r.min, r.max], "°C"),
            };
            legenda(ui, &paradas(ui.visuals()), std::array::from_fn(|i| { let v = a + (z - a) * i as f64 / 4.; if i == 4 { format!("{} {u}", n3(v)) } else { n3(v) } }));
        }
        fraco(ui, format!("{} {} · {} mm · {} s", r.elementos, tr("elementos"), fmt((r.lado_max * 100.).round() / 100.), n3(r.segundos)));
        fraco(ui, tr("Regime parado, propriedades fixas e sem radiação. Não mostra quanto tempo a peça leva para esquentar."));
        self.calor = Some((hash, (r, tensao)));
    }

    /// Balão no ponto de máximo, e no de mínimo da temperatura.
    pub fn overlay(&self, ui: &egui::Ui, p: &egui::Painter, rect: egui::Rect, cam: &crate::render::Camera) {
        let ponto = |onde: [f64; 3], texto: String, cor| {
            if let Some(at) = cam.project(rect, glam::Vec3::from(onde.map(|v| v as f32))) {
                crate::simulacao_ui::balao(p, ui, at, &texto, cor);
            }
        };
        match (self.ver, &self.calor) {
            (Ver::Temperatura, Some((_, (r, _)))) => {
                ponto(r.onde_max, format!("{} {} °C", tr("máx."), n3(r.max)), crate::theme::st_err());
                ponto(r.onde_min, format!("{} {} °C", tr("mín."), n3(r.min)), crate::theme::accent(ui.visuals()));
            }
            (Ver::Tensao, Some((_, (_, Some(r))))) => ponto(r.onde_vm, format!("{} {} MPa", tr("máx."), n3(r.vm_max)), crate::theme::st_err()),
            _ => {}
        }
    }

    /// Pinta o resultado no lugar da peça. Devolve se pintou.
    pub fn decorar(&self, v: &egui::Visuals, t: f64, s: &mut Scene) -> bool {
        if !self.mostrando() {
            return false;
        }
        let pal = paradas(v);
        let ponto = |pos: [f32; 3], nrm: [f32; 3], x: f64| {
            let c = rampa(&pal, x.clamp(0., 1.) as f32);
            MeshVertex { pos, nrm, col: [c[0], c[1], c[2], 1.], mat: [1., 0., 1., 0.] }
        };
        let (malha, tri): (Vec<MeshVertex>, &Vec<[u32; 3]>) = match (self.ver, &self.modal, &self.calor) {
            (Ver::Modo(i), Some((_, r)), _) => {
                // o maior movimento vira 8 % do tamanho da peça, e vai e volta em 2 s
                let lado = |k: usize| r.pos.iter().fold([f32::MAX, f32::MIN], |a, p| [a[0].min(p[k]), a[1].max(p[k])]);
                let diag = (0..3).map(lado).map(|[a, b]| (b - a).powi(2)).sum::<f32>().sqrt();
                let f = 0.08 * diag * if self.parado { 1. } else { (t * std::f64::consts::PI).sin() as f32 };
                let pts = r.pos.iter().zip(&r.nrm).zip(&r.modos[i].desloc);
                (pts.map(|((p, n), d)| ponto([0, 1, 2].map(|k| p[k] + d[k] * f), *n, f64::from(d.iter().map(|x| x * x).sum::<f32>().sqrt()))).collect(), &r.tri)
            }
            (Ver::Temperatura, _, Some((_, (r, _)))) => {
                let faixa = (r.max - r.min).max(1e-9);
                (r.pos.iter().zip(&r.nrm).zip(&r.temp).map(|((p, n), t)| ponto(*p, *n, (f64::from(*t) - r.min) / faixa)).collect(), &r.tri)
            }
            (Ver::Tensao, _, Some((_, (_, Some(r))))) => (r.pos.iter().zip(&r.nrm).zip(&r.vm).map(|((p, n), x)| ponto(*p, *n, f64::from(*x) / r.vm_max.max(1e-12))).collect(), &r.tri),
            _ => return false,
        };
        s.mesh = malha;
        s.indices = tri.iter().flatten().copied().collect();
        true
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::simulacao as sim;

    /// O calor do exemplo aponta faces que existem, sem repetir face entre as duas condições, e uma face
    /// que some é apontada pelo nome da condição.
    #[test]
    fn exemplo_de_calor_fica_pronto_para_calcular() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let r = fenkra_solidos::recompute(&sim::suporte());
        let b = &r.bodies[0];
        let mut e = exemplo(b, "Aço 1020");
        assert_eq!((e.condutividade, e.dilatacao, e.referencia), (52., 12., 20.));
        let c = condicoes(b, &e).unwrap();
        let (Termica::Temperatura { faces: quente, valor }, Termica::Conveccao { faces: ar, .. }) = (&c[0], &c[1]) else { panic!("{c:?}") };
        assert!(*valor == 100. && !quente.is_empty() && !ar.is_empty() && quente.iter().all(|f| !ar.contains(f)));
        // troca de calor não digitada: falta um dado, não é zero
        let mut sem = e.clone();
        sem.condicoes[1].tipo = TipoTermico::Conveccao { h: 0., ambiente: 20. };
        assert_eq!(condicoes(b, &sem), Err(sem.condicoes[1].nome.clone()));
        e.condicoes[1].faces.clear();
        assert_eq!(condicoes(b, &e), Err(e.condicoes[1].nome.clone()));
    }

    /// Material sem fonte registrada começa zerado: nada é inventado.
    #[test]
    fn material_sem_fonte_comeca_vazio() {
        assert_eq!((novo("Latão").condutividade, novo("Latão").dilatacao), (0., 0.));
        for s in SUGESTOES {
            assert!(fenkra_core::materiais::MATERIAIS.iter().any(|m| m.nome == s.0), "{}", s.0);
        }
    }

    #[test]
    fn calor_desfaz_e_refaz() {
        let mut d = sim::suporte();
        d.estudos.push(Estudo::default());
        let antes = d.clone();
        d.estudos[0].termico = Some(novo("Aço 1020"));
        d.estudos[0].modos = Some(3);
        let mut h = crate::historico::Historico::new(64);
        h.registrar(antes, &d);
        let (volta, _) = h.desfazer(d.clone()).unwrap();
        assert!(volta.estudos[0].termico.is_none() && volta.estudos[0].modos.is_none());
        let (de_novo, _) = h.refazer(volta).unwrap();
        assert_eq!(de_novo.estudos, d.estudos);
    }

    /// Resultado de outra peça não pinta nada; o da peça de agora põe a cor quente em quem está quente.
    #[test]
    fn so_pinta_o_que_esta_em_dia() {
        let r = ResultadoTermico { pos: vec![[0.; 3], [1., 0., 0.], [0., 1., 0.]], nrm: vec![[0., 0., 1.]; 3], tri: vec![[0, 1, 2]], temp: vec![20., 60., 100.], min: 20., max: 100., ..Default::default() };
        let mut f = Fisica { calor: Some((7, (r, None))), agora: [0, 7], ver: Ver::Temperatura, ..Default::default() };
        let v = egui::Visuals::light();
        let mut s = Scene::default();
        assert!(f.decorar(&v, 0., &mut s));
        assert_eq!((s.mesh.len(), s.indices.len()), (3, 3));
        let fim = paradas(&v)[3];
        assert!((0..3).all(|k| (s.mesh[2].col[k] - fim[k]).abs() < 1e-5));
        f.agora = [0, 8];
        assert!(!f.mostrando() && !f.decorar(&v, 0., &mut s));
        f.agora = [0, 7];
        f.ver = Ver::Tensao;
        assert!(!f.mostrando());
    }
}
