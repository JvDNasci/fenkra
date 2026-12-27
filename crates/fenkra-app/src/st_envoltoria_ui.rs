// SPDX-License-Identifier: LGPL-2.1-or-later
//! B636: na janela do pórtico, a envoltória da plataforma (piso, permanente, guarda-corpo, degraus e
//! horizontal). A conta é a de `fenkra_solidos::st_envoltoria`, a mesma da linha de comando e do MCP;
//! aqui só se preenche o caso, se calcula em outro fio e se mostra o resultado. Campo vazio quer dizer
//! "não considerada", e a tela diz isso: o valor da carga é do engenheiro responsável.

use crate::app::{App, Sel};
use crate::i18n::tr;
use eframe::egui::{self, RichText, Stroke};
use fenkra_core::{expr::eval_str, Document, FeatureKind, Id};
use crate::textos_envoltoria::mensagem;
use fenkra_solidos::st_envoltoria::{self as env, Caso, Gravada, Montagem, Saida, CAMPOS_DAS_CARGAS, CAMPOS_DOS_COEFICIENTES, CAMPOS_DOS_MEMBROS};
use fenkra_solidos::st_portico_doc::CasoPortico;
use fenkra_solidos::st_verifica_ligacao::LigacaoVerificada;
use fenkra_solidos::st_verifica_solda::{self as vs, SoldaVerificada};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

/// Cargas, na ordem da tela: nome, unidade e dica.
pub(crate) const CARGAS: [(&str, &str, &str); 9] = [
    ("Sobrecarga do piso", "kN/m²", "Carga variável no piso, repartida pela largura de influência de cada membro de piso."),
    ("Permanente do piso", "kN/m²", "Peso fixo sobre o piso (chapa, revestimento). O peso próprio das barras já entra sozinho."),
    ("Guarda-corpo, horizontal distribuída", "kN/m", "Carga horizontal ao longo do travessão superior, para fora e para dentro."),
    ("Guarda-corpo, vertical distribuída", "kN/m", "Carga para baixo ao longo do travessão superior."),
    ("Guarda-corpo, horizontal pontual", "N", "Força horizontal num ponto do travessão superior por vez."),
    ("Guarda-corpo, vertical pontual", "N", "Força para baixo num ponto do travessão superior por vez."),
    ("Degraus, distribuída", "kN/m", "Carga para baixo ao longo de cada degrau."),
    ("Degraus, pontual", "N", "Força para baixo no meio de um degrau por vez."),
    ("Horizontal na plataforma", "N", "Força horizontal total no piso, nos quatro sentidos (+X, -X, +Y, -Y), um por vez."),
];

/// Coeficientes editáveis, na ordem de `CAMPOS_DOS_COEFICIENTES`: nome, padrão e de onde ele vem.
const COEFICIENTES: [(&str, &str, &str); 3] = [
    ("γg (permanente)", "1,25", "Padrão 1,25: ponderação do peso próprio de estrutura metálica na combinação normal da NBR 8800."),
    ("γq (variável)", "1,5", "Padrão 1,5: ponderação da ação variável de uso na combinação normal da NBR 8800."),
    ("Limite de flecha (L/)", "350", "Padrão 350: flecha de viga de piso limitada a L/350 (NBR 8800, anexo C)."),
];

/// O que o engenheiro preenche. Texto vazio = carga não considerada.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Campos {
    /// na ordem de `CARGAS`
    pub cargas: [String; 9],
    pub piso: Vec<Id>,
    pub escada: Vec<Id>,
    pub guarda: Vec<Id>,
    pub trav: Vec<Id>,
    pub degraus: Vec<Id>,
    pub deixar_soltas: bool,
    /// na ordem de `COEFICIENTES`; vazio = o padrão
    pub coeficientes: [String; 3],
}

impl Campos {
    /// Preenche os membros pelo nome que o assistente de escada e guarda-corpo dá.
    pub fn sugerir(&mut self, doc: &Document) {
        let s = env::sugestao(doc);
        (self.piso, self.escada, self.guarda, self.trav, self.degraus) = (s.piso, s.escada, s.guarda, s.trav, s.degraus);
    }

    fn listas(&self) -> [&Vec<Id>; 5] {
        [&self.piso, &self.escada, &self.guarda, &self.trav, &self.degraus]
    }

    /// Como fica na peça.
    fn gravada(&self) -> Gravada {
        let digitados = CAMPOS_DAS_CARGAS.into_iter().zip(&self.cargas).chain(CAMPOS_DOS_COEFICIENTES.into_iter().zip(&self.coeficientes));
        Gravada {
            valores: digitados.filter(|x| !x.1.trim().is_empty()).map(|(k, t)| (k.to_string(), t.trim().to_string())).collect(),
            membros: CAMPOS_DOS_MEMBROS.into_iter().zip(self.listas()).filter(|x| !x.1.is_empty()).map(|(k, ids)| (k.to_string(), ids.iter().map(|i| i.0).collect())).collect(),
            deixar_soltas: self.deixar_soltas,
        }
    }

    fn da_gravada(g: &Gravada) -> Campos {
        let texto = |k: &str| g.valores.get(k).cloned().unwrap_or_default();
        let ids = |i: usize| -> Vec<Id> { g.membros.get(CAMPOS_DOS_MEMBROS[i]).map(|v| v.iter().map(|x| Id(*x)).collect()).unwrap_or_default() };
        Campos { cargas: CAMPOS_DAS_CARGAS.map(texto), coeficientes: CAMPOS_DOS_COEFICIENTES.map(texto), piso: ids(0), escada: ids(1), guarda: ids(2), trav: ids(3), degraus: ids(4), deixar_soltas: g.deixar_soltas }
    }
}

/// O valor de um campo: vazio = `None` (não considerada).
pub(crate) fn valor(doc: &Document, texto: &str) -> Result<Option<f64>, String> {
    let t = texto.trim();
    if t.is_empty() {
        return Ok(None);
    }
    let vars = doc.eval_params().map_err(|e| e.to_string())?;
    let v = eval_str(t, &vars).map_err(|e| e.to_string())?;
    if v.is_finite() && v >= 0. {
        Ok(Some(v))
    } else {
        Err(tr("a carga não pode ser negativa").to_string())
    }
}

/// O caso de carga da tela e o que impede a conta. Os apoios marcados na peça valem; sem nenhum, a
/// análise apoia os pés.
pub(crate) fn caso_da_tela(doc: &Document, c: &Campos, fy: f64, k: f64) -> (Caso, Vec<String>) {
    let mut faltas = vec![];
    let mut v = [0.; 9];
    for (i, t) in c.cargas.iter().enumerate() {
        match valor(doc, t) {
            Ok(x) => v[i] = x.unwrap_or(0.),
            Err(e) => faltas.push(format!("{}: {e}", tr(CARGAS[i].0))),
        }
    }
    let [carga, permanente, gh, gv, gph, gpv, dq, dp, plataforma] = v;
    let padrao = Caso::default();
    let mut coef = [padrao.gg, padrao.gq, padrao.limite];
    for (i, t) in c.coeficientes.iter().enumerate() {
        match valor(doc, t) {
            Ok(None) => {}
            Ok(Some(x)) if x > 0. => coef[i] = x,
            Ok(Some(_)) => faltas.push(format!("{}: {}", tr(COEFICIENTES[i].0), tr("o coeficiente precisa ser maior que zero"))),
            Err(e) => faltas.push(format!("{}: {e}", tr(COEFICIENTES[i].0))),
        }
    }
    if (carga > 0. || permanente > 0. || plataforma > 0.) && c.piso.is_empty() {
        faltas.push(tr("Há carga de piso preenchida: escolha os membros de piso.").to_string());
    }
    if [gh, gv, gph, gpv].iter().any(|x| *x > 0.) && c.trav.is_empty() {
        faltas.push(tr("Há carga de guarda-corpo preenchida: escolha o travessão superior.").to_string());
    }
    if (dq > 0. || dp > 0.) && c.degraus.is_empty() {
        faltas.push(tr("Há carga de degrau preenchida: escolha os degraus.").to_string());
    }
    let caso = Caso {
        fy,
        k,
        carga,
        permanente,
        gh,
        gv,
        gph,
        gpv,
        dq,
        dp,
        plataforma,
        piso: c.piso.clone(),
        escada: c.escada.clone(),
        guarda: c.guarda.clone(),
        trav: c.trav.clone(),
        degraus: c.degraus.clone(),
        apoios: CasoPortico::ler(doc).apoios,
        deixar_soltas: c.deixar_soltas,
        gg: coef[0],
        gq: coef[1],
        limite: coef[2],
        ..padrao
    };
    (caso, faltas)
}

/// Tudo o que a conta devolve.
pub(crate) struct Pronto {
    pub mont: Montagem,
    pub saida: Saida,
    pub soldas: Vec<SoldaVerificada>,
    /// combinação que manda em cada cordão
    pub combs: Vec<String>,
    pub ligacoes: Vec<LigacaoVerificada>,
    pub avisos: Vec<String>,
    pub soltas: Vec<(String, usize)>,
    /// γg, γq e limite de flecha usados
    pub coeficientes: [f64; 3],
}

/// Envoltória das barras, das soldas e das ligações. `parar` é consultado entre uma combinação e outra.
pub(crate) fn calcular(doc: &Document, caso: &Caso, fw: f64, parar: &dyn Fn() -> bool) -> Result<Pronto, String> {
    let _memoria = fenkra_solidos::lembrar_estrutura();
    let mont = caso.montar(doc)?;
    let saida = caso.calcular_com(&mont, doc, parar)?;
    let casos = caso.casos(doc, &mont, parar)?;
    let (soldas, combs, ligacoes) = env::verificar_envoltoria(doc, &casos, &vs::Opcoes { fw, fy: caso.fy }, &caso.fora, parar)?;
    let avisos = env::carregados(doc, caso).1;
    let pedidos = caso.pedidos();
    let soltas = if pedidos.is_empty() { vec![] } else { mont.pontas_soltas(doc, &pedidos) };
    Ok(Pronto { mont, saida, soldas, combs, ligacoes, avisos, soltas, coeficientes: [caso.gg, caso.gq, caso.limite] })
}

type Resposta = Arc<OnceLock<Result<Arc<Pronto>, String>>>;

/// A conta pedida: em outro fio, ou já pronta.
#[derive(Clone)]
struct Conta {
    doc: Arc<Document>,
    caso: Caso,
    fw: f64,
    parar: Arc<AtomicBool>,
    resposta: Resposta,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Linha {
    Barra(Id, usize),
    Solda(usize),
    Ligacao(Id),
}

#[derive(Clone, Default)]
pub(crate) struct Estado {
    pub campos: Campos,
    /// documento (nome e arquivo) a que os campos pertencem
    dono: Option<String>,
    /// o que estava gravado na peça na última leitura, e os campos que vieram disso
    lida: Option<Gravada>,
    base: Campos,
    /// um campo de texto está sendo digitado: grava quando sair dele
    editando: bool,
    conta: Option<Conta>,
    /// o resultado é do que está na tela agora
    atual: bool,
    sem_cor: bool,
    escolhida: Option<Linha>,
    recusa: Option<String>,
    /// a janela limpa a seleção do 3D depois de desenhar
    consumiu: bool,
    acender: Option<Id>,
    /// demonstração: preenche os campos e calcula sozinha
    pub demo: bool,
    calcular_logo: bool,
}

impl Estado {
    pub fn demonstrar(&mut self, doc: &Document, dono: String) {
        self.campos = campos_da_demo(doc);
        self.base = self.campos.clone();
        self.dono = Some(dono);
        self.demo = true;
        self.calcular_logo = true;
    }

    /// Traz para a tela o que a peça guarda, ao abrir outra peça ou quando o gravado muda (desfazer,
    /// refazer). Sem nada gravado, os membros são os sugeridos e nada é escrito até a pessoa mexer.
    pub(crate) fn sincronizar(&mut self, app: &App) {
        let doc = app.doc();
        let gravada = Gravada::ler(doc);
        let dono = dono_de(app);
        if self.dono.as_ref() != Some(&dono) {
            self.cancelar();
            *self = Estado { dono: Some(dono), ..Estado::default() };
        } else if self.lida == gravada {
            return;
        }
        self.campos = match &gravada {
            Some(g) => Campos::da_gravada(g),
            None => {
                let mut c = Campos::default();
                c.sugerir(doc);
                // o mesmo parâmetro que a linha de comando usa quando o piso não é informado
                if doc.eval_params().is_ok_and(|v| v.contains_key("carga_piso")) {
                    c.cargas[0] = "carga_piso".into();
                }
                c
            }
        };
        self.base = self.campos.clone();
        self.lida = gravada;
    }

    /// Desiste da conta em andamento.
    pub fn cancelar(&mut self) {
        if let Some(c) = self.conta.take_if(|c| c.resposta.get().is_none()) {
            c.parar.store(true, Ordering::Relaxed);
        }
    }

    fn pronto(&self) -> Option<&Arc<Pronto>> {
        self.conta.as_ref().and_then(|c| c.resposta.get()).and_then(|r| r.as_ref().ok())
    }
}

/// Identifica o documento aberto: campos de uma peça não valem para outra.
pub(crate) fn dono_de(app: &App) -> String {
    format!("{}|{:?}", app.doc().name, app.open.file)
}

fn e_membro(doc: &Document, id: Id) -> bool {
    matches!(doc.feature(id).map(|f| &f.kind), Some(FeatureKind::StructMember(_)))
}

/// Membros que a pessoa acabou de clicar no 3D ou na árvore.
fn clicados(app: &App) -> Vec<Id> {
    let mut v: Vec<Id> = app.picks.iter().filter_map(|p| if let crate::picking::Pick::Face { owner, .. } = p { Some(*owner) } else { None }).collect();
    if let Sel::Feature(id) = app.sel {
        v.push(id);
    }
    v.extend(app.multi.borrow().iter().copied());
    let mut unicos: Vec<Id> = vec![];
    for id in v {
        if e_membro(app.doc(), id) && !unicos.contains(&id) {
            unicos.push(id);
        }
    }
    unicos
}

/// Os cinco campos de membros na caixa de seleção comum.
fn membros_ui(app: &App, ui: &mut egui::Ui, st: &mut Estado) {
    let doc = app.doc();
    let ctx = ui.ctx().clone();
    let picked = clicados(app);
    // com um comando aberto, o clique é dele
    let recebe = app.session.is_none();
    if recebe {
        crate::campos::inicio(&ctx, 0xB636_u64 << 32, crate::campos::assinatura(&picked));
    } else {
        crate::campos::suspender(&ctx, true);
    }
    let nome = |id: &Id| doc.name_of(*id);
    let c = &mut st.campos;
    let trav_antes = c.trav.clone();
    for (salt, rotulo, lista) in [
        ("env_piso", "Membros de piso", &mut c.piso),
        ("env_escada", "Membros da escada", &mut c.escada),
        ("env_guarda", "Membros do guarda-corpo", &mut c.guarda),
        ("env_trav", "Travessão superior", &mut c.trav),
        ("env_degraus", "Membros que são degraus", &mut c.degraus),
    ] {
        lista.retain(|id| e_membro(doc, *id));
        crate::campo_unico::varios(ui, salt, rotulo, crate::contrato::TipoEntrada::Feature, lista, &picked, &nome, None, None, false, &mut |_, _, _| {});
    }
    // o travessão só aceita travessão: o que entrou de errado sai, com o motivo
    let mut recusa = None;
    c.trav.retain(|id| match env::recusa_no_travessao(&doc.name_of(*id)) {
        Some(m) if !trav_antes.contains(id) => {
            recusa = Some(format!("{}: {}", doc.name_of(*id), crate::i18n::tr_msg(&m).to_string()));
            false
        }
        Some(_) => false,
        None => true,
    });
    if recusa.is_some() {
        st.recusa = recusa;
    } else if c.trav != trav_antes {
        st.recusa = None;
    }
    if let Some(m) = &st.recusa {
        ui.label(RichText::new(crate::i18n::tr_msg(&m).to_string()).color(crate::theme::st_warn()).small());
    }
    if recebe {
        st.consumiu = crate::campos::fim(&ctx);
    } else {
        crate::campos::suspender(&ctx, false);
    }
}

fn cargas_ui(doc: &Document, ui: &mut egui::Ui, st: &mut Estado) {
    let mut editando = false;
    egui::Grid::new("env_cargas").num_columns(3).show(ui, |ui| {
        for (i, (nome, unidade, dica)) in CARGAS.iter().enumerate() {
            ui.label(tr(nome)).on_hover_text(tr(dica));
            editando |= ui.add_sized([76., ui.spacing().interact_size.y], egui::TextEdit::singleline(&mut st.campos.cargas[i]).hint_text(tr("vazio"))).on_hover_text(tr(dica)).has_focus();
            match valor(doc, &st.campos.cargas[i]) {
                Ok(None) => ui.label(RichText::new(tr("não considerada")).color(crate::theme::st_warn()).small()),
                Ok(Some(v)) if v == 0. => ui.label(RichText::new(tr("zero: não aplicada")).color(crate::theme::st_warn()).small()),
                Ok(Some(v)) => ui.label(RichText::new(format!("{} {unidade}", crate::simulacao_ui::n3(v))).small()),
                Err(e) => ui.label(RichText::new(crate::i18n::tr_msg(&e).to_string()).color(crate::theme::st_err()).small()),
            };
            ui.end_row();
        }
    });
    egui::CollapsingHeader::new(tr("Coeficientes")).id_salt("env_coeficientes").default_open(false).show(ui, |ui| {
        egui::Grid::new("env_coef").num_columns(2).show(ui, |ui| {
            for (i, (nome, padrao, dica)) in COEFICIENTES.iter().enumerate() {
                ui.label(tr(nome)).on_hover_text(tr(dica));
                editando |= ui.add_sized([76., ui.spacing().interact_size.y], egui::TextEdit::singleline(&mut st.campos.coeficientes[i]).hint_text(*padrao)).on_hover_text(tr(dica)).has_focus();
                ui.end_row();
            }
        });
    });
    st.editando = editando;
    ui.label(RichText::new(tr("Referência de obra (NR-18, 18.9.4.2 a): 90 kgf/m, ou 0,88 kN/m, na horizontal. É só informação: o valor é do engenheiro responsável.")).weak().small());
}

fn cor_da_situacao(s: &str) -> Option<egui::Color32> {
    match s {
        "não atende" => Some(crate::theme::st_err()),
        "no limite" => Some(crate::theme::st_warn()),
        "atende" => Some(crate::theme::st_ok()),
        _ => None,
    }
}

fn legenda(ui: &mut egui::Ui) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(tr("Cor por aproveitamento:")).small());
        ui.label(RichText::new(format!("■ {}", tr("até 90 %"))).color(crate::theme::st_ok()).small());
        ui.label(RichText::new(format!("■ {}", tr("de 90 a 100 %"))).color(crate::theme::st_warn()).small());
        ui.label(RichText::new(format!("■ {}", tr("acima de 100 %"))).color(crate::theme::st_err()).small());
        ui.label(RichText::new(format!("┄ {}", tr("não verificada"))).weak().small());
    });
}

fn barras_ui(doc: &Document, ui: &mut egui::Ui, st: &mut Estado, p: &Pronto) {
    let mut ordem: Vec<&env::LinhaRes> = p.saida.linhas.iter().collect();
    let peso = |l: &env::LinhaRes| match l.situacao {
        "não atende" => 0,
        "não verificada" => 1,
        _ => 2,
    };
    ordem.sort_by(|a, b| peso(a).cmp(&peso(b)).then(b.pior.total_cmp(&a.pior)));
    // só na vertical: a combinação quebra em linhas; a barra deitada ficava por cima dos campos de cima
    egui::ScrollArea::vertical().id_salt("env_barras_rol").max_height(320.).show(ui, |ui| {
        egui::Grid::new("env_barras").num_columns(4).striped(true).show(ui, |ui| {
            for h in ["Barra", "Aproveitamento", "Situação", "Combinação que manda"] {
                ui.label(RichText::new(tr(h)).strong());
            }
            ui.end_row();
            for l in ordem {
                let esta = Linha::Barra(l.comando, l.linha);
                let mut dica = format!("{} · {}: {:.0} % · {}: {:.2} mm", l.perfil, tr("resistência"), 100. * l.util, tr("flecha"), l.flecha);
                l.avisos.iter().for_each(|a| dica += &format!("\n⚠ {}", mensagem(a)));
                if ui.selectable_label(st.escolhida == Some(esta), format!("{} · {}", doc.name_of(l.comando), l.linha + 1)).on_hover_text(dica.as_str()).clicked() {
                    st.escolhida = (st.escolhida != Some(esta)).then_some(esta);
                }
                let uso = if l.situacao == "não verificada" && l.pior <= 0. { "-".to_string() } else { format!("{:.0} %", (100. * l.pior).ceil()) };
                ui.label(uso).on_hover_text(dica.as_str());
                let t = RichText::new(tr(l.situacao));
                ui.label(match cor_da_situacao(l.situacao) {
                    Some(c) => t.color(c),
                    None => t.weak(),
                })
                .on_hover_text(dica.as_str());
                ui.add(egui::Label::new(RichText::new(mensagem(&l.combinacao)).small()).wrap());
                ui.end_row();
            }
        });
    });
    if let Some(Linha::Barra(id, linha)) = st.escolhida {
        if let Some(l) = p.saida.linhas.iter().find(|l| l.comando == id && l.linha == linha) {
            for a in &l.avisos {
                ui.label(RichText::new(format!("⚠ {}", mensagem(a))).color(crate::theme::st_warn()).small());
            }
        }
    }
}

fn texto_da_junta(estado: &vs::Estado, uso: Option<f64>) -> (String, egui::Color32) {
    match (estado, uso) {
        (vs::Estado::NaoVerificada(m), _) => (format!("{} - {}", tr("NÃO VERIFICADA"), mensagem(m)), crate::theme::st_warn()),
        (e, u) => (
            format!("{:.0} % · {}", (100. * u.unwrap_or(0.)).ceil(), tr(if *e == vs::Estado::Reprovada { "reprovada" } else { "verificada" })),
            if *e == vs::Estado::Reprovada { crate::theme::st_err() } else { crate::theme::st_ok() },
        ),
    }
}

fn juntas_ui(ui: &mut egui::Ui, st: &mut Estado, p: &Pronto) {
    ui.label(RichText::new(tr("Soldas e ligações")).strong());
    let estados = p.soldas.iter().map(|s| &s.estado).chain(p.ligacoes.iter().map(|l| &l.estado));
    let (mut ok, mut ruins, mut sem) = (0, 0, 0);
    for e in estados {
        match e {
            vs::Estado::Verificada => ok += 1,
            vs::Estado::Reprovada => ruins += 1,
            vs::Estado::NaoVerificada(_) => sem += 1,
        }
    }
    if ok + ruins + sem == 0 {
        ui.label(RichText::new(tr("A peça não tem cordão de solda nem ligação.")).weak());
        return;
    }
    ui.label(format!("{ok} {} · {ruins} {} · {sem} {}", tr("verificadas"), tr("reprovadas"), tr("NÃO VERIFICADAS")));
    egui::ScrollArea::vertical().id_salt("env_juntas_rol").max_height(320.).show(ui, |ui| {
        for (i, s) in p.soldas.iter().enumerate() {
            let (t, cor) = texto_da_junta(&s.estado, s.aproveitamento);
            let esta = Linha::Solda(i);
            let mut dica = format!("{} × {}\n{}\n{}", s.pecas[0], s.pecas[1], p.combs.get(i).map(|c| mensagem(c)).unwrap_or_default(), mensagem(&s.conta));
            s.avisos.iter().for_each(|a| dica += &format!("\n⚠ {}", mensagem(a)));
            if ui.selectable_label(st.escolhida == Some(esta), RichText::new(format!("{}: {t}", s.nome)).color(cor).small()).on_hover_text(dica).clicked() {
                st.escolhida = (st.escolhida != Some(esta)).then_some(esta);
            }
        }
        for l in &p.ligacoes {
            let (t, cor) = texto_da_junta(&l.estado, l.aproveitamento);
            let esta = Linha::Ligacao(l.feature);
            if ui.selectable_label(st.escolhida == Some(esta), RichText::new(format!("{}: {t}", l.nome)).color(cor).small()).on_hover_text(l.contas.iter().chain(&l.avisos).map(|t| mensagem(t)).collect::<Vec<_>>().join("\n")).clicked() {
                st.escolhida = (st.escolhida != Some(esta)).then_some(esta);
                st.acender = st.escolhida.map(|_| l.feature);
            }
        }
    });
}

fn resultado_ui(app: &App, ui: &mut egui::Ui, st: &mut Estado, p: &Pronto) {
    let doc = app.doc();
    let ruins = p.saida.linhas.iter().filter(|l| l.situacao == "não atende").count();
    let sem = p.saida.linhas.iter().filter(|l| l.situacao == "não verificada").count();
    ui.label(format!("{} {} · {ruins} {} · {sem} {}", p.saida.combinacoes.len(), tr("combinações"), tr("não atendem"), tr("sem verificação")));
    ui.label(RichText::new(format!("{}: {}", tr("Apoios"), tr(p.mont.como_apoiou))).small());
    for a in &p.avisos {
        ui.label(RichText::new(format!("⚠ {}", mensagem(a))).color(crate::theme::st_warn()).small());
    }
    let padrao = Caso::default();
    for (i, (usado, normal)) in p.coeficientes.iter().zip([padrao.gg, padrao.gq, padrao.limite]).enumerate() {
        if *usado != normal {
            ui.label(RichText::new(format!("⚠ {}: {} = {usado} ({} {})", tr("Fora do padrão"), tr(COEFICIENTES[i].0), tr("padrão"), COEFICIENTES[i].1)).color(crate::theme::st_warn()));
        }
    }
    if !p.mont.deixadas.is_empty() {
        ui.label(RichText::new(format!("⚠ {}: {}", tr("Fora da conta, inclusive o peso"), mensagem(&p.mont.deixadas.join(", ")))).color(crate::theme::st_warn()).small());
    }
    if !p.soltas.is_empty() {
        let t: Vec<String> = p.soltas.iter().map(|(m, n)| format!("{m} ({n})")).collect();
        ui.label(RichText::new(format!("⚠ {}: {}", tr("Pontas sem ligação"), t.join(", "))).color(crate::theme::st_warn()).small());
    }
    let mut cor = !st.sem_cor;
    ui.checkbox(&mut cor, tr("Cor por aproveitamento no 3D")).on_hover_text(tr("Pinta barras e cordões pelo resultado da envoltória, no lugar das cores das cargas digitadas."));
    st.sem_cor = !cor;
    legenda(ui);
    barras_ui(doc, ui, st, p);
    juntas_ui(ui, st, p);
}

/// A seção da envoltória dentro da janela do pórtico.
pub(crate) fn painel(app: &App, ui: &mut egui::Ui, st: &mut Estado, fy: f64, k: f64, fw: f64) {
    let doc = app.doc();
    st.sincronizar(app);
    ui.label(RichText::new(tr("Pré-dimensionamento: quem aprova é o engenheiro.")).color(crate::theme::st_warn()));
    cargas_ui(doc, ui, st);
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Membros que recebem as cargas")).strong());
        if ui.button(tr("Sugerir de novo")).on_hover_text(tr("Refaz as listas pelos nomes que o assistente de escada e guarda-corpo dá. Confira antes de calcular.")).clicked() {
            st.campos.sugerir(doc);
            st.recusa = None;
        }
    });
    membros_ui(app, ui, st);
    ui.checkbox(&mut st.campos.deixar_soltas, tr("Deixar de fora o que não chega a um apoio")).on_hover_text(tr("Membros sem carga e sem caminho até um apoio saem da conta, com o peso deles, e são listados."));
    let (caso, faltas) = caso_da_tela(doc, &st.campos, fy, k);
    for f in &faltas {
        ui.label(RichText::new(format!("✖ {f}")).color(crate::theme::st_err()).small());
    }
    ui.label(RichText::new(format!("{}: {} × {} + {} × {} · {} L/{}", tr("Combinações"), caso.gg, tr("permanente"), caso.gq, tr("variável"), tr("flecha limite"), caso.limite)).weak().small());
    ui.label(RichText::new(tr("Entram o peso próprio das barras e os apoios marcados acima (sem nenhum, os pés). As cargas digitadas em nós e linhas não entram nesta envoltória. Vento, impacto e fadiga não são considerados.")).weak().small());
    st.atual = st.conta.as_ref().is_some_and(|c| c.caso == caso && c.fw == fw && *c.doc == *doc);
    let rodando = st.conta.as_ref().is_some_and(|c| c.resposta.get().is_none());
    let pedir = std::mem::take(&mut st.calcular_logo);
    if rodando {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new(tr("Calculando a envoltória…")).weak());
            if ui.button(tr("Cancelar")).on_hover_text(tr("Para a conta na combinação seguinte.")).clicked() {
                st.cancelar();
            }
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    } else {
        let clicou = ui.add_enabled(faltas.is_empty(), egui::Button::new(tr("Calcular envoltória"))).on_hover_text(tr("Resolve todas as combinações e verifica barras, soldas e ligações, sem travar a tela.")).clicked();
        if (clicou || pedir) && faltas.is_empty() {
            let conta = Conta { doc: Arc::new(doc.clone()), caso, fw, parar: Arc::default(), resposta: Arc::default() };
            let (doc, caso, parar, resposta, ctx) = (conta.doc.clone(), conta.caso.clone(), conta.parar.clone(), conta.resposta.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                let r = calcular(&doc, &caso, fw, &|| parar.load(Ordering::Relaxed));
                let _ = resposta.set(r.map(Arc::new));
                ctx.request_repaint();
            });
            st.conta = Some(conta);
            st.atual = true;
            st.escolhida = None;
        }
    }
    let Some(resposta) = st.conta.as_ref().and_then(|c| c.resposta.get().cloned()) else { return };
    if !st.atual {
        ui.label(RichText::new(tr("Os dados mudaram desde o último cálculo: calcule de novo.")).color(crate::theme::st_warn()));
        return;
    }
    match resposta {
        Ok(p) => resultado_ui(app, ui, st, &p),
        Err(m) => {
            ui.label(RichText::new(mensagem(&m)).color(crate::theme::st_err()));
        }
    }
}

/// Grava na peça o que mudou na tela, num passo do histórico.
fn guardar(app: &mut App, st: &mut Estado) {
    if st.editando || st.campos == st.base || st.dono.as_ref() != Some(&dono_de(app)) {
        return;
    }
    let nova = st.campos.gravada();
    st.base = st.campos.clone();
    let mut doc = app.open.doc.clone();
    nova.gravar(&mut doc);
    if doc == app.open.doc {
        return;
    }
    let antes = std::mem::replace(&mut app.open.doc, doc);
    // o que foi gravado não muda a conta: o resultado em dia continua em dia
    if let Some(c) = st.conta.as_mut().filter(|c| *c.doc == antes) {
        c.doc = Arc::new(app.open.doc.clone());
    }
    app.push_undo_pub(antes);
    st.lida = Gravada::ler(app.doc());
}

/// O que a janela faz com o `App` depois de desenhar: grava os campos, limpa o clique usado e acende a
/// ligação.
pub(crate) fn aplicar(app: &mut App, st: &mut Estado) {
    guardar(app, st);
    if std::mem::take(&mut st.consumiu) {
        app.picks.clear();
        app.sel = Sel::None;
        app.multi.borrow_mut().clear();
    }
    if let Some(id) = st.acender.take() {
        app.sel = Sel::Feature(id);
    }
}

/// No 3D: barras e cordões na cor do aproveitamento, com a linha escolhida destacada. `false` quando não
/// há resultado em dia para desenhar.
pub(crate) fn overlay(painter: &egui::Painter, proj: &dyn Fn([f64; 3]) -> Option<egui::Pos2>, st: &Estado, visuals: &egui::Visuals) -> bool {
    let Some(p) = st.pronto().filter(|_| st.atual && !st.sem_cor) else { return false };
    let destaque = crate::theme::accent(visuals);
    let pintar = |a: egui::Pos2, b: egui::Pos2, cor: egui::Color32, grossura: f32, escolhida: bool, tracejada: bool| {
        if escolhida {
            painter.line_segment([a, b], Stroke::new(grossura + 6., destaque));
        }
        let traco = Stroke::new(grossura, cor);
        if tracejada {
            painter.extend(egui::Shape::dashed_line(&[a, b], traco, 7., 5.));
        } else {
            painter.line_segment([a, b], traco);
        }
    };
    for l in &p.saida.linhas {
        let esta = st.escolhida == Some(Linha::Barra(l.comando, l.linha));
        let cor = cor_da_situacao(l.situacao).unwrap_or_else(|| visuals.weak_text_color());
        for (b, _) in p.mont.p.barras.iter().zip(&p.mont.origem).filter(|(_, o)| **o == (l.comando, l.linha)) {
            if let (Some(a), Some(z)) = (proj(p.mont.p.nos[b.i].p), proj(p.mont.p.nos[b.j].p)) {
                pintar(a, z, cor, 4., esta, l.situacao == "não verificada");
            }
        }
    }
    for (i, s) in p.soldas.iter().enumerate() {
        let esta = st.escolhida == Some(Linha::Solda(i));
        for l in &s.linhas {
            if let (Some(a), Some(z)) = (proj(l[0]), proj(l[1])) {
                pintar(a, z, crate::st_portico_ui::cor_da_solda(s), 3.5, esta, s.aproveitamento.is_none());
            }
        }
    }
    true
}

/// Valores de exemplo da demonstração (não são recomendação de projeto).
pub(crate) fn campos_da_demo(doc: &Document) -> Campos {
    let mut c = Campos { deixar_soltas: true, ..Campos::default() };
    c.sugerir(doc);
    c.piso = doc.features.iter().filter(|f| f.name == "Vigas").map(|f| f.id).collect();
    for (i, v) in [(0, "3"), (1, "0,5"), (2, "0,88"), (3, "0"), (8, "500")] {
        c.cargas[i] = v.into();
    }
    c
}

/// `FENKRA_DEMO_PORTICO=g`: plataforma de 3 × 1 m a 2 m do chão com guarda-corpo de um lado.
pub(crate) fn documento_da_demo() -> Document {
    use fenkra_core::*;
    let s = |x: &str| x.to_string();
    let mut d = Document::new("Plataforma com guarda-corpo");
    let mut membro = |nome: &str, kind: SectionKind, familia: &str, dims: &[&str], linhas: &[[[f64; 3]; 2]]| {
        let paths = linhas.iter().map(|l| CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(l[0]), b: PointRef::Fixed(l[1]), start: s("0"), end: s("0") }))).collect();
        let id = d.add_feature(FeatureKind::StructMember(StructMember {
            paths,
            family: s(familia),
            designation: dims.join("x"),
            kind,
            dims: dims.iter().map(|x| s(x)).collect(),
            anchor: 0,
            angle: s("0"),
            off_x: s("0"),
            off_y: s("0"),
            ext1: s("0"),
            ext2: s("0"),
            corner: CornerMode::Nenhum,
            gap: s("0"),
            joints: vec![],
            material: String::new(),
            mirror: false,
            tube_bend: None,
            fit: Default::default(),
        }));
        if let Some(f) = d.feature_mut(id) {
            f.name = nome.into();
        }
    };
    let q = SectionKind::TuboQuadrado;
    let r = SectionKind::TuboRedondo;
    membro("Pilares", q, "Tubo quadrado", &["100", "5"], &[[[0., 0., 0.], [0., 0., 2000.]], [[3000., 0., 0.], [3000., 0., 2000.]], [[0., 1000., 0.], [0., 1000., 2000.]], [[3000., 1000., 0.], [3000., 1000., 2000.]]]);
    membro("Vigas", q, "Tubo quadrado", &["100", "5"], &[[[0., 0., 2000.], [3000., 0., 2000.]], [[0., 1000., 2000.], [3000., 1000., 2000.]]]);
    membro("Travessas", q, "Tubo quadrado", &["100", "5"], &[[[0., 0., 2000.], [0., 1000., 2000.]], [[3000., 0., 2000.], [3000., 1000., 2000.]]]);
    let y = -66.85;
    membro("Guarda-corpo: montantes", r, "Tubo redondo", &["33.7", "2.6"], &[[[0., y, 1850.], [0., y, 3100.]], [[1500., y, 1850.], [1500., y, 3100.]], [[3000., y, 1850.], [3000., y, 3100.]]]);
    membro("Guarda-corpo: travessão superior", r, "Tubo redondo", &["33.7", "2.6"], &[[[0., y, 3100.], [3000., y, 3100.]]]);
    membro("Guarda-corpo: rodapé", SectionKind::BarraChata, "Barra chata", &["3", "200"], &[[[0., -48.5, 2150.], [3000., -48.5, 2150.]]]);
    for x in &mut d.references {
        x.visible = false;
    }
    d
}
