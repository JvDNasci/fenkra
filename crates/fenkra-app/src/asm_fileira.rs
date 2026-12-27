// SPDX-License-Identifier: LGPL-2.1-or-later
//! Painel da fileira de prendedores (B621). O modelo mora em `fenkra_montagem::fileiras`; aqui ficam a
//! escolha da face e da guia, as marcas na vista, as setas de passo e distância e a linha da árvore.
//!
//! Com o painel aberto a fileira já é calculada e os prendedores aparecem na vista, mas os arquivos das
//! peças não mudam: os furos só são gravados ao concluir. Cancelar volta a montagem que o painel recebeu.

use crate::app::{fmt, App};
use crate::asm_ui::AsmState;
use crate::estilo::Estado as Papel;
use crate::i18n::tr;
use crate::paineis::{self, Encaixe, Painel};
use crate::picking::Pick;
use crate::render::Camera;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke};
use fenkra_core::Id;
use fenkra_montagem::fileiras::{self, Acao, Divisao, Fileira, Guia, Leve, BORDA_MINIMA, ENTRE_LINHAS_MINIMO, PASSO_MINIMO};
use fenkra_montagem::{releitura, Assembly, NodeKind, V3};
use fenkra_solidos::biblioteca::{self, Familia, TipoFixador};
use glam::Vec3;

#[path = "asm_fileira_extra.rs"]
mod extra;

pub const PAINEL: &str = "fileira_prendedores";
/// Altura inicial: cabem o suporte, o prendedor e a distribuição sem rolar.
const ALTURA: f32 = 720.;
/// Raio da marca de um prendedor, em pontos de tela.
const RAIO: f32 = 5.;
/// Prendedor de partida: rebite embutido de 1/8 pol.
const PARTIDA: (&str, &str) = ("an426", "AN426-4");

/// Quem recebe o próximo clique na vista.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Alvo {
    Face,
    Guia,
    /// a borda oposta
    Oposta,
    /// outra guia, pela ordem; o número seguinte ao último cria mais uma
    Extra(usize),
    /// peças que a fileira respeita
    Estacao,
}

pub struct Estado {
    /// a fileira na montagem; `None` enquanto faltam a face e a guia
    pub id: Option<Id>,
    /// como a montagem estava ao abrir: é para onde Cancelar volta
    antes: Assembly,
    modificada: bool,
    /// a regra em edição
    pub regra: Fileira,
    /// a face de apoio já foi escolhida
    pub face: bool,
    pub alvo: Alvo,
    /// prendedor escolhido na vista, para pular ou trocar no assistente
    pub foco: Option<(u16, u16)>,
    /// contornos do que foi escolhido, no sistema da peça
    contorno_face: Vec<Vec<V3>>,
    contorno_guia: Vec<Vec<V3>>,
    /// contornos da borda oposta e das outras guias
    contorno_extras: Vec<Vec<V3>>,
    /// parte da fileira escolhida para editar em grupo
    grupo: fileiras::AlvoGrupo,
    /// curvas e sketches da peça que servem de guia
    curvas: Vec<(Id, String)>,
    /// o que houve de errado no último clique
    recusa: Option<String>,
    /// demonstração: o painel aparece rolado até o fim, com o avançado aberto
    mostrar_fim: bool,
}

impl Estado {
    fn tem_guia(&self) -> bool {
        !matches!(&self.regra.guia, Guia::Arestas(v) if v.is_empty())
    }

    /// Erro que impede a fileira inteira (e não um prendedor).
    fn erro<'a>(&self, a: &'a Assembly) -> Option<&'a str> {
        let f = a.fileira(self.id?)?;
        f.avisos.iter().find(|x| x.erro && x.pontos.is_empty()).map(|x| x.texto.as_str())
    }

    pub fn pode_concluir(&self, a: &Assembly) -> bool {
        self.face && self.tem_guia() && self.id.is_some() && self.erro(a).is_none()
    }
}

/// Famílias que servem numa fileira, na ordem da lista: rebites, pinos com colar e parafusos.
pub fn servem() -> Vec<&'static Familia> {
    let mut v: Vec<&Familia> = biblioteca::familias().iter().filter(|f| fileiras::serve(f)).collect();
    v.sort_by_key(|f| match f.tipo {
        TipoFixador::Rebite => 0,
        TipoFixador::PinoComColar => 1,
        _ => 2,
    });
    v
}

/// Abre o painel numa fileira que já existe, ou numa nova.
pub fn abrir(st: &mut AsmState, id: Option<Id>) -> Result<(), String> {
    st.dir().ok_or("salve a montagem antes: as peças dos fixadores são gravadas na pasta dela")?;
    let antes = st.asm.clone();
    let existe = id.and_then(|i| st.asm.fileira(i)).cloned();
    let regra = match &existe {
        Some(f) => f.clone(),
        None => {
            let lib = biblioteca::publica();
            let fam = lib.familia(PARTIDA.0).ok_or("família desconhecida")?;
            let t = fam.tamanho(PARTIDA.1).ok_or("família desconhecida")?;
            let mut f = Fileira::nova(Id(0), [0.; 3], releitura::Viva::Geometria { id: Id(0) }, Guia::Arestas(vec![]), fam, t);
            f.nome = tr("Fileira").to_string();
            f
        }
    };
    let mut e = Estado {
        id: existe.as_ref().map(|f| f.id),
        antes,
        modificada: st.modified,
        regra,
        face: existe.is_some(),
        alvo: if existe.is_some() { Alvo::Guia } else { Alvo::Face },
        foco: None,
        contorno_face: vec![],
        contorno_guia: vec![],
        contorno_extras: vec![],
        grupo: fileiras::AlvoGrupo::Linha(0),
        curvas: vec![],
        recusa: None,
        mostrar_fim: false,
    };
    if let Some(f) = e.id.and_then(|i| st.asm.fileira_mut(i)) {
        f.em_edicao = true;
        e.regra.em_edicao = true;
    }
    reler(st, &mut e);
    st.sel = None;
    st.fileira = Some(e);
    st.fixadores = None;
    st.dirty = true;
    Ok(())
}

/// Lê de novo o contorno da face, o traço da guia e as curvas da peça.
fn reler(st: &mut AsmState, e: &mut Estado) {
    (e.contorno_face, e.contorno_guia, e.contorno_extras, e.curvas) = Default::default();
    if !e.face {
        return;
    }
    let Some(full) = arquivo(st, e.regra.comp) else { return };
    let Ok(lp) = st.cache.get(&full, true) else { return };
    e.curvas = lp.result.curves.iter().map(|c| c.id).chain(lp.result.sketches.iter().map(|s| s.feature)).map(|id| (id, lp.doc.name_of(id))).collect();
    let Some(forma) = lp.shape.as_ref() else { return };
    e.contorno_face = forma.face_copy(e.regra.apoio).and_then(|f| f.free_edges()).unwrap_or_default();
    let traco = |g: &Guia| -> Vec<Vec<V3>> {
        match g {
            Guia::Arestas(v) => v.iter().filter_map(|(p, _)| forma.edge_at(*p).ok()).collect(),
            Guia::Curva { feature } => lp.result.curves.iter().filter(|c| c.id == *feature).map(|c| c.pts.clone()).collect(),
        }
    };
    e.contorno_guia = traco(&e.regra.guia);
    e.contorno_extras = e.regra.segunda.iter().map(|b| &b.guia).chain(e.regra.guias_extras.iter().map(|g| &g.guia)).flat_map(traco).collect();
}

fn arquivo(st: &AsmState, comp: Id) -> Option<std::path::PathBuf> {
    let NodeKind::Part { path } = &st.asm.node(comp)?.kind else { return None };
    Some(fenkra_montagem::load::full_path(st.dir().as_deref(), path))
}

/// Leva a regra para a montagem e resolve. A fileira nasce quando há face e guia.
pub fn aplicar(st: &mut AsmState, e: &mut Estado) {
    if e.id.is_none() && !(e.face && e.tem_guia()) {
        return;
    }
    let mut f = e.regra.clone();
    f.em_edicao = true;
    let id = match e.id.and_then(|i| st.asm.fileira_mut(i)) {
        Some(v) => {
            // o que é calculado continua o da montagem: as chaves e os componentes são os mesmos
            (f.id, f.grupo) = (v.id, v.grupo);
            (f.pontos, f.vagas, f.pecas) = (std::mem::take(&mut v.pontos), std::mem::take(&mut v.vagas), std::mem::take(&mut v.pecas));
            (f.avisos, f.assinatura) = (std::mem::take(&mut v.avisos), std::mem::take(&mut v.assinatura));
            *v = f;
            v.id
        }
        None => st.asm.add_fileira(f),
    };
    e.id = Some(id);
    st.modified = true;
    st.solve();
    if let Some(f) = st.asm.fileira(id) {
        e.regra = f.clone();
        e.foco = e.foco.filter(|k| f.pontos.iter().any(|p| (p.linha, p.pos) == *k) || f.vagas.iter().any(|v| (v.0, v.1) == *k));
    }
}

/// Mudança vinda do assistente de prendedores. Com a caixa da fileira aberta ela entra na regra em
/// edição; fechada, é um passo de desfazer, e os furos já saem certos.
pub fn editar_regra(st: &mut AsmState, id: Id, f: impl FnOnce(&mut Fileira)) {
    if let Some(mut e) = st.fileira.take() {
        if e.id == Some(id) {
            f(&mut e.regra);
            aplicar(st, &mut e);
        }
        st.fileira = Some(e);
        return;
    }
    let Some(mut nova) = st.asm.fileira(id).cloned() else { return };
    f(&mut nova);
    if st.asm.fileira(id) == Some(&nova) {
        return;
    }
    st.push_undo();
    if let Some(v) = st.asm.fileira_mut(id) {
        *v = nova;
    }
    st.solve();
}

/// Concluir: grava os furos nas peças e guarda um passo de desfazer só.
pub fn concluir(st: &mut AsmState, e: Estado) {
    if !e.pode_concluir(&st.asm) {
        st.fileira = Some(e);
        return;
    }
    if let Some(f) = e.id.and_then(|i| st.asm.fileira_mut(i)) {
        f.em_edicao = false;
    }
    st.solve();
    if st.asm == e.antes {
        st.modified = e.modificada;
    } else {
        st.undo.push(e.antes);
        st.redo.clear();
        st.modified = true;
    }
    st.sel = None;
    st.fantasma_novo = true;
}

/// Cancelar: tudo volta, inclusive a fileira recém-criada.
pub fn cancelar(st: &mut AsmState, e: Estado) {
    st.asm = e.antes;
    st.solve();
    st.modified = e.modificada;
    st.sel = None;
    st.dirty = true;
}

/// Ponto da aresta clicada que serve de referência: um vértice da malha está na aresta mesmo na curva.
fn ponto_da_aresta(pts: &[V3]) -> Option<V3> {
    match pts {
        [] | [_] => None,
        [a, b] => Some([0, 1, 2].map(|k| (a[k] + b[k]) / 2.)),
        v => Some(v[v.len() / 2]),
    }
}

/// Um clique na vista, conforme o campo ativo. `linha` são os pontos da aresta clicada, no mundo.
pub fn receber(st: &mut AsmState, e: &mut Estado, p: Pick, linha: &[V3]) -> Result<(), String> {
    let (body, face) = match p {
        Pick::Face { body, point, .. } => (body, Some(point.map(|v| v as f64))),
        Pick::Edge { body, .. } => (body, None),
        _ => return Err("escolha uma face ou uma aresta de uma peça".into()),
    };
    let comp = st.comp_de(body).ok_or("componente não encontrado")?;
    if st.asm.fileira_da_peca(comp).is_some() {
        return Err("este é um prendedor da montagem: escolha uma face ou aresta das chapas".into());
    }
    let full = arquivo(st, comp).ok_or("a face precisa ser de uma peça desta montagem: abra o subconjunto")?;
    let pl = st.asm.node(comp).map(|n| n.placement).unwrap_or_default();
    if e.alvo == Alvo::Estacao {
        return extra::alternar_estacao(&mut e.regra, comp);
    }
    let lp = st.cache.get(&full, true)?;
    if let Some(q) = face {
        if e.alvo != Alvo::Face && e.tem_guia() {
            return Err("o campo ativo é a guia: clique numa aresta, ou ative a face de apoio".into());
        }
        let q = pl.to_local(q);
        let viva = releitura::viva_da_face(lp, q).ok_or("esta face não serve de apoio")?;
        if e.face && e.regra.comp != comp {
            e.regra.guia = Guia::Arestas(vec![]);
            // as outras guias eram da peça de antes
            e.regra.segunda = None;
            e.regra.guias_extras.clear();
        }
        (e.regra.comp, e.regra.apoio, e.regra.viva_apoio, e.face) = (comp, q, viva, true);
        e.alvo = Alvo::Guia;
        return Ok(());
    }
    let pts: Vec<V3> = linha.iter().map(|q| pl.to_local(*q)).collect();
    let q = ponto_da_aresta(&pts).ok_or("aresta sem pontos")?;
    if e.face && e.regra.comp != comp {
        return Err("a guia precisa ser da mesma peça da face de apoio".into());
    }
    let viva = releitura::viva_da_aresta(lp, q);
    if !e.face {
        // só a aresta: a face maior das duas vira apoio, e aparece no campo para trocar
        let (f, v) = releitura::face_maior_da_aresta(lp, q).ok_or("esta aresta não tem face de apoio")?;
        (e.regra.comp, e.regra.apoio, e.regra.viva_apoio, e.face) = (comp, f, v, true);
    }
    if e.alvo == Alvo::Face {
        e.alvo = Alvo::Guia;
    }
    let mut v = match extra::guia_do_alvo(&e.regra, e.alvo) {
        Guia::Arestas(v) => v,
        Guia::Curva { .. } => vec![],
    };
    // clicar de novo tira
    let perto = |a: V3| (0..3).map(|k| (a[k] - q[k]).powi(2)).sum::<f64>().sqrt() < 0.01;
    match v.iter().position(|(a, _)| perto(*a)) {
        Some(i) => {
            v.remove(i);
        }
        None => v.push((q, viva)),
    }
    extra::guardar_guia(&mut e.regra, e.alvo, v);
    Ok(())
}

pub fn apos_viewport(app: &mut App) -> bool {
    if !app.asm.as_ref().is_some_and(|s| s.fileira.is_some()) {
        return false;
    }
    let picks = std::mem::take(&mut app.picks);
    let st = app.asm.as_mut().expect("montagem aberta");
    let Some(mut e) = st.fileira.take() else { return true };
    if let Some(p) = picks.into_iter().next_back() {
        let linha = match p {
            Pick::Edge { body, edge, .. } => st.view.as_ref().map(|r| crate::picking::edge_polyline(r, body, edge)).unwrap_or_default(),
            _ => vec![],
        };
        e.recusa = receber(st, &mut e, p, &linha).err();
        if e.recusa.is_none() {
            reler(st, &mut e);
            aplicar(st, &mut e);
        }
        st.fantasma_novo = true;
    }
    st.fileira = Some(e);
    true
}

/// Enter conclui, Esc cancela, Tab inverte e Del pula o prendedor escolhido.
pub fn teclas(app: &mut App, ctx: &egui::Context) {
    // com o assistente aberto por cima, as teclas não são desta caixa
    if !app.asm.as_ref().is_some_and(|s| s.fileira.is_some() && s.fixadores.is_none()) || ctx.egui_wants_keyboard_input() {
        return;
    }
    let tecla = |k| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
    let (enter, esc, tab, del) = (tecla(egui::Key::Enter), tecla(egui::Key::Escape), tecla(egui::Key::Tab), tecla(egui::Key::Delete));
    let st = app.asm.as_mut().expect("montagem aberta");
    let Some(mut e) = st.fileira.take() else { return };
    if esc {
        return cancelar(st, e);
    }
    if enter {
        return concluir(st, e);
    }
    if tab {
        e.regra.cabeca_oposta = !e.regra.cabeca_oposta;
        aplicar(st, &mut e);
    }
    if let (true, Some((l, p))) = (del, e.foco) {
        e.regra.definir_excecao(l, p, Some(Acao::Pular));
        aplicar(st, &mut e);
    }
    st.fileira = Some(e);
}

// ---------------------------------------------------------------- painel

/// Campo de seleção: mostra o que foi escolhido e, ao clicar, recebe o próximo clique da vista.
fn caixa(ui: &mut egui::Ui, e: &mut Estado, alvo: Alvo, rotulo: &str, texto: String, dica: &str) {
    ui.horizontal(|ui| {
        ui.add_sized([96., 20.], egui::Label::new(tr(rotulo)).truncate());
        let ativa = e.alvo == alvo;
        let cor = if ativa { crate::theme::accent(ui.visuals()) } else { ui.visuals().weak_text_color() };
        let b = egui::Button::new(RichText::new(texto).color(cor)).truncate().stroke(Stroke::new(if ativa { 1.5 } else { 0.5 }, cor)).min_size(egui::vec2(crate::ui_ext::sobra(ui), 24.));
        if ui.add(b).on_hover_text(tr(dica)).clicked() {
            e.alvo = alvo;
        }
    });
}

fn linha(ui: &mut egui::Ui, rotulo: &str, dica: &str, corpo: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.add_sized([96., 20.], egui::Label::new(tr(rotulo)).truncate()).on_hover_text(tr(dica));
        corpo(ui);
    });
}

fn resumo(ui: &mut egui::Ui, st: &AsmState, e: &Estado) {
    let Some(f) = e.id.and_then(|i| st.asm.fileira(i)) else {
        let falta = if e.face { "Falta a guia: clique numa aresta da face." } else { "Falta a face de apoio: clique nela na vista." };
        ui.label(RichText::new(tr(falta)).small().weak());
        return;
    };
    let faixa = |v: Vec<f64>| {
        let (a, b) = v.iter().fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(*x), b.max(*x)));
        if b - a < 0.005 { fmt((b * 100.).round() / 100.) } else { format!("{}–{}", fmt((a * 100.).round() / 100.), fmt((b * 100.).round() / 100.)) }
    };
    if !f.pontos.is_empty() {
        let pega = faixa(f.pontos.iter().map(|p| p.pega()).collect());
        let l = faixa(f.pontos.iter().map(|p| p.comprimento).collect());
        let n = f.pontos.len();
        ui.label(RichText::new(format!("{n} {} · {} {pega} mm · L {l} mm", tr(if n == 1 { "prendedor" } else { "prendedores" }), tr("pega"))).small());
        let nomes: Vec<String> = f.atravessadas().iter().map(|c| st.asm.name_of(*c)).collect();
        ui.add(egui::Label::new(RichText::new(format!("{} {}", tr("Atravessa:"), nomes.join(", "))).small()).truncate());
    }
    for a in &f.avisos {
        let (s, cor) = if a.erro { ("✖", crate::theme::st_err()) } else { ("⚠", crate::theme::st_warn()) };
        ui.add(egui::Label::new(RichText::new(format!("{s} {}", crate::textos_fileira::mensagem(&a.texto))).small().color(cor)).wrap());
    }
}

fn suporte(ui: &mut egui::Ui, st: &AsmState, e: &mut Estado) -> bool {
    let mut releu = false;
    let nome = if e.face { st.asm.name_of(e.regra.comp) } else { tr("clique na face").to_string() };
    caixa(ui, e, Alvo::Face, "Face de apoio", nome, "A face plana ou curva onde a cabeça encosta. O eixo de cada prendedor é a normal dela naquele ponto.");
    let guia = match &e.regra.guia {
        Guia::Arestas(v) if v.is_empty() => tr("clique numa aresta").to_string(),
        Guia::Arestas(v) => format!("{} {}", v.len(), tr(if v.len() == 1 { "aresta" } else { "arestas" })),
        Guia::Curva { feature } => e.curvas.iter().find(|c| c.0 == *feature).map_or(tr("Curva").to_string(), |c| c.1.clone()),
    };
    caixa(ui, e, Alvo::Guia, "Guia", guia, "A aresta que a fileira acompanha. Clique em outras que se tocam para seguir em cadeia; clicar de novo tira.");
    if let Some(m) = &e.recusa {
        ui.add(egui::Label::new(RichText::new(format!("✖ {}", crate::i18n::tr_msg(&m).to_string())).small().color(crate::theme::st_err())).wrap());
    }
    ui.horizontal(|ui| {
        if !e.curvas.is_empty() {
            let mut nova = None;
            ui.menu_button(tr("Usar curva da peça"), |ui| {
                for (id, nome) in &e.curvas {
                    if ui.button(nome).clicked() {
                        nova = Some(*id);
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text(tr("Uma curva ou sketch da própria peça, projetado na face."));
            if let Some(feature) = nova {
                e.regra.guia = Guia::Curva { feature };
                releu = true;
            }
        }
        if e.tem_guia() && ui.button(tr("Limpar guia")).on_hover_text(tr("Tira todas as arestas da guia para escolher de novo.")).clicked() {
            e.regra.guia = Guia::Arestas(vec![]);
            e.alvo = Alvo::Guia;
            releu = true;
        }
    });
    if matches!(e.regra.guia, Guia::Curva { .. }) {
        ui.checkbox(&mut e.regra.outro_lado, tr("Do outro lado da curva")).on_hover_text(tr("A curva fica no meio da face: escolha de que lado dela a fileira corre."));
    }
    crate::chapa_unif_ui::inverter(ui, &mut e.regra.cabeca_oposta);
    releu
}

/// O prendedor em uso e o caminho para trocá-lo: família, tamanho, comprimento e pilha são do assistente.
fn prendedor(ui: &mut egui::Ui, e: &Estado) -> bool {
    let f = &e.regra;
    let fam = biblioteca::publica().familia(&f.familia);
    let texto = format!("{} · {}", fam.map_or(f.familia.as_str(), |x| x.norma.as_str()), f.tamanho);
    let mut abrir = false;
    linha(ui, "Prendedor", "Trocar o tipo mantém as posições e refaz furo, comprimento e lista de peças.", |ui| {
        // nome de norma é comprido: quebra em linhas em vez de ser cortado
        ui.add(egui::Label::new(texto.as_str()).wrap()).on_hover_text(texto.as_str());
    });
    ui.add_enabled_ui(e.id.is_some(), |ui| {
        abrir = ui.button(tr("Assistente de prendedores…")).on_hover_text(tr("Tabela com cada ponto: troque família, tamanho, comprimento e pilha.")).clicked();
    });
    abrir
}

fn distribuicao(ui: &mut egui::Ui, f: &mut Fileira, vars: &crate::editor::Vars) {
    let expr = crate::editor::expr;
    ui.horizontal(|ui| {
        let por_passo = matches!(f.divisao, Divisao::Passo { .. });
        if ui.selectable_label(por_passo, tr("Por passo")).on_hover_text(tr("Distância fixa entre vizinhos; a quantidade sai do comprimento da guia.")).clicked() && !por_passo {
            // a troca leva o passo que está valendo
            let p = f.pontos.iter().filter(|p| p.linha == 0).map(|p| p.p).collect::<Vec<_>>();
            let passo = p.first().zip(p.get(1)).map_or(20., |(a, b)| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt());
            f.divisao = Divisao::Passo { passo: fmt((passo * 10.).round() / 10.), centrar: true };
        }
        if ui.selectable_label(!por_passo, tr("Por quantidade")).on_hover_text(tr("Tantos por linha, igualmente espaçados entre as folgas das pontas.")).clicked() && por_passo {
            let n = f.pontos.iter().filter(|p| p.linha == 0).count().max(2);
            f.divisao = Divisao::Quantidade { n: n.to_string() };
        }
    });
    match &mut f.divisao {
        Divisao::Passo { passo, centrar } => {
            expr(ui, "Passo da fileira", passo, vars, "mm");
            ui.checkbox(centrar, tr("Centrar na guia")).on_hover_text(tr("Divide a sobra pelas duas pontas. Desligado, a contagem começa na folga do início."));
        }
        Divisao::Quantidade { n } => expr(ui, "Prendedores por linha", n, vars, ""),
    }
    expr(ui, "Distância da guia", &mut f.distancia, vars, "mm");
    expr(ui, "Folga no início", &mut f.folga_ini, vars, "mm");
    expr(ui, "Folga no fim", &mut f.folga_fim, vars, "mm");
    expr(ui, "Número de linhas", &mut f.linhas, vars, "");
    if f.linhas.trim() != "1" {
        // entre duas bordas o vão sai da largura: a medida só serve às outras guias
        if f.segunda.is_none() || !f.guias_extras.is_empty() {
            expr(ui, "Distância entre linhas", &mut f.entre_linhas, vars, "mm");
        }
        ui.checkbox(&mut f.alternada, tr("Alternar as linhas")).on_hover_text(tr("Desloca meio passo uma linha sim, outra não."));
    }
}

/// Acima disto o painel avisa antes de concluir. O recorte cresce com o quadrado dos furos (o kernel
/// classifica cada um contra uma face com todas as bordas): medido, 500 levam perto de um minuto por peça.
const MUITOS_FUROS: usize = 200;

fn furos(ui: &mut egui::Ui, f: &mut Fileira, vars: &crate::editor::Vars) {
    ui.checkbox(&mut f.furar, tr("Furar as peças")).on_hover_text(tr("Ao concluir, cada peça atravessada recebe um comando de furo com todos os centros. A cabeça embutida escareia a peça de fora."));
    if !f.furar {
        return;
    }
    if f.pontos.len() > MUITOS_FUROS {
        ui.add(egui::Label::new(RichText::new(tr("São muitos furos: concluir pode levar minutos. Dá para concluir sem furar e ligar os furos no fim.")).small().color(crate::theme::st_warn())).wrap());
    }
    ui.horizontal(|ui| {
        for (k, t) in ["Justo", "Médio", "Folgado"].into_iter().enumerate() {
            if ui.selectable_label(f.furo.is_empty() && f.folga as usize == k, tr(t)).on_hover_text(tr("Dentro da faixa de furo que a biblioteca traz para o prendedor.")).clicked() {
                f.folga = k as u8;
                f.furo.clear();
            }
        }
        if ui.selectable_label(!f.furo.is_empty(), tr("Medida própria")).on_hover_text(tr("Digite o diâmetro do furo.")).clicked() && f.furo.is_empty() {
            f.furo = fmt(f.pontos.first().map_or(5., |p| p.furo));
        }
    });
    if !f.furo.is_empty() {
        crate::editor::expr(ui, "Diâmetro do furo", &mut f.furo, vars, "mm");
    } else if let Some(p) = f.pontos.first() {
        ui.label(RichText::new(format!("Ø {} mm", fmt(p.furo))).small().weak());
    }
}

/// O prendedor escolhido na vista e a lista dos que fogem da regra.
fn excecoes(ui: &mut egui::Ui, e: &mut Estado) {
    let nome = fileiras::rotulo;
    match e.foco {
        None => {
            ui.label(RichText::new(tr("Clique na marca de um prendedor para pular só ele. O tipo de cada um se troca no assistente.")).small().weak());
        }
        Some((l, p)) => {
            let acao = e.regra.excecao(l, p).cloned();
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{} {}", tr("Prendedor"), nome(l, p))).strong());
                let mut como = |ui: &mut egui::Ui, ligado: bool, texto: &str, dica: &str, nova: Option<Acao>| {
                    if ui.selectable_label(ligado, tr(texto)).on_hover_text(tr(dica)).clicked() && !ligado {
                        e.regra.definir_excecao(l, p, nova);
                    }
                };
                como(ui, acao.is_none(), "Igual", "Segue a regra da fileira.", None);
                como(ui, acao == Some(Acao::Pular), "Pular", "Tira este prendedor e o furo dele. Atalho: Del.", Some(Acao::Pular));
            });
        }
    }
    if e.regra.excecoes.is_empty() {
        return;
    }
    let mut tirar = None;
    egui::ScrollArea::vertical().id_salt("fileira_excecoes").max_height(90.).auto_shrink([false, true]).show(ui, |ui| {
        for x in &e.regra.excecoes {
            ui.horizontal(|ui| {
                let t = match &x.acao {
                    Acao::Pular => tr("pulado").to_string(),
                    Acao::Trocar { tamanho, .. } => tamanho.clone(),
                };
                if ui.selectable_label(e.foco == Some((x.linha, x.pos)), RichText::new(format!("{}  {t}", nome(x.linha, x.pos))).small()).clicked() {
                    e.foco = Some((x.linha, x.pos));
                }
                if ui.small_button("✖").on_hover_text(tr("Volta este prendedor à regra da fileira.")).clicked() {
                    tirar = Some((x.linha, x.pos));
                }
            });
        }
    });
    if let Some((l, p)) = tirar {
        e.regra.definir_excecao(l, p, None);
    }
}

fn avancado(ui: &mut egui::Ui, f: &mut Fileira) {
    let dv = |ui: &mut egui::Ui, v: &mut f64, rotulo: &str, unidade: &str, faixa: std::ops::RangeInclusive<f64>, padrao: f64, dica: &str| {
        ui.add(crate::ui_ext::dv(v).speed(0.05).range(faixa).suffix(unidade.to_string()).padrao(padrao).rotulo(tr(rotulo)).dica(tr(dica)));
    };
    ui.label(RichText::new(tr("Mínimos que avisam (regra prática)")).small().strong()).on_hover_text(tr("Valores de partida usuais em chapa rebitada, tirados de material de ensino. Não são norma: ajuste ao seu projeto. A fileira só avisa, nunca muda."));
    let cone = biblioteca::publica().familia(&f.familia).is_some_and(|x| x.gerador.contains("escareado"));
    let padrao = BORDA_MINIMA[cone as usize];
    let mut borda = f.min_borda.unwrap_or(padrao);
    let antes = borda;
    dv(ui, &mut borda, "Centro até a borda", " × Ø", 0. ..=20., padrao, "Distância mínima do centro à borda da peça, em diâmetros. De partida: 2 na cabeça saliente e 2,5 na embutida.");
    if borda != antes {
        f.min_borda = (borda != padrao).then_some(borda);
    }
    dv(ui, &mut f.min_passo, "Passo mínimo", " × Ø", 0. ..=50., PASSO_MINIMO, "Distância mínima entre vizinhos da mesma linha, em diâmetros.");
    dv(ui, &mut f.min_entre, "Entre linhas", " × Ø", 0. ..=50., ENTRE_LINHAS_MINIMO, "Distância mínima entre prendedores de linhas diferentes, em diâmetros.");
    dv(ui, &mut f.vao, "Vão máximo na pega", " mm", 0. ..=200., fenkra_montagem::pilhas::VAO_PADRAO, "O maior espaço vazio entre duas peças que ainda conta como a mesma pega.");
    linha(ui, "Malha", "Só muda o desenho na tela: medidas, furos e lista de peças são os mesmos.", |ui| {
        for (v, t, d) in [
            (Leve::Auto, "Automática", "Usa a malha mais leve a partir de 200 componentes."),
            (Leve::Sempre, "Leve", "Sempre a malha mais leve."),
            (Leve::Nunca, "Completa", "Sempre a malha completa."),
        ] {
            if ui.selectable_label(f.leve == v, tr(t)).on_hover_text(tr(d)).clicked() {
                f.leve = v;
            }
        }
    });
}

pub fn painel(app: &mut App, ctx: &egui::Context, area: Rect) {
    if app.settings.bench != crate::settings::Bench::Montagem {
        return;
    }
    let Some(st) = app.asm.as_mut() else { return };
    // o assistente aberto toma o lugar desta caixa; ao fechar, ela volta
    if st.fixadores.is_some() {
        return;
    }
    let Some(mut e) = st.fileira.take() else { return };
    // desfazer com o painel aberto pode ter levado a fileira
    if e.id.is_some_and(|i| st.asm.fileira(i).is_none()) {
        return;
    }
    let vars: crate::editor::Vars = st.asm.vars().into_iter().collect();
    let cfg = Painel { nome: PAINEL.into(), titulo: tr("Fileira de prendedores").to_string(), padrao: paineis::ao_lado_da_arvore(area), largura: 340., redimensiona: true };
    let mut posicao = app.settings.painel(PAINEL, Encaixe::Esquerda);
    posicao.altura = posicao.altura.or(Some(ALTURA.min(area.height() - 16.)));
    let original = e.regra.clone();
    let (mut ok, mut nao, mut releu, mut assistente) = (false, false, false, false);
    let saida = paineis::mostrar(ctx, area, &cfg, posicao, |ui| {
        let motivo = (!e.pode_concluir(&st.asm)).then(|| match (e.erro(&st.asm), e.face) {
            (Some(m), _) => crate::i18n::tr_msg(&m).to_string(),
            (None, true) => tr("Falta a guia: clique numa aresta da face.").to_string(),
            (None, false) => tr("Falta a face de apoio: clique nela na vista.").to_string(),
        });
        ui.horizontal(|ui| {
            ok = crate::barra_comando::concluir(ui, motivo.as_deref(), tr("Grava os furos nas peças. Atalho: Enter."));
            nao = crate::barra_comando::discreto(ui, tr("✖ Cancelar").to_string(), 88.).on_hover_text(tr("Desfaz tudo o que mudou desde que a caixa abriu.")).clicked();
        });
        resumo(ui, st, &e);
        egui::ScrollArea::vertical().id_salt("fileira_corpo").auto_shrink([false, true]).show(ui, |ui| {
            crate::editor::section(ui, "Suporte");
            releu = suporte(ui, st, &mut e);
            releu |= extra::guias(ui, &mut e, &vars);
            crate::editor::section(ui, "Prendedor");
            assistente = prendedor(ui, &e);
            crate::editor::section(ui, "Distribuição");
            distribuicao(ui, &mut e.regra, &vars);
            crate::editor::section(ui, "Estações");
            extra::estacoes(ui, st, &mut e, &vars);
            crate::editor::section(ui, "Furos");
            furos(ui, &mut e.regra, &vars);
            extra::estagios(ui, st, &mut e.regra, &vars);
            crate::editor::section(ui, "Conferência");
            extra::conferencia(ui, &mut e.regra, &vars);
            crate::editor::section(ui, "Editar em grupo");
            extra::grupos(ui, &mut e, &vars);
            crate::editor::section(ui, "Um prendedor só");
            excecoes(ui, &mut e);
            egui::CollapsingHeader::new(tr("Avançado")).id_salt("fileira_avancado").open(e.mostrar_fim.then_some(true)).show(ui, |ui| {
                linha(ui, "Nome", "Nome da fileira na árvore.", |ui| {
                    ui.add(egui::TextEdit::singleline(&mut e.regra.nome).desired_width(crate::ui_ext::sobra(ui) - 8.));
                });
                avancado(ui, &mut e.regra);
            });
            if e.mostrar_fim {
                ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
            }
        });
    });
    if let Some(p) = saida.movido {
        app.settings.guardar_painel(PAINEL, p);
    }
    if nao {
        return cancelar(st, e);
    }
    if releu {
        reler(st, &mut e);
    }
    if e.regra != original {
        aplicar(st, &mut e);
    }
    if ok {
        return concluir(st, e);
    }
    let id = e.id;
    st.fileira = Some(e);
    if assistente {
        crate::asm_fixadores::abrir(st, id);
    }
}

// ---------------------------------------------------------------- vista

fn projetar(cam: &Camera, rect: Rect, q: V3) -> Option<Pos2> {
    cam.project(rect, Vec3::new(q[0] as f32, q[1] as f32, q[2] as f32))
}

fn contorno(p: &egui::Painter, cam: &Camera, rect: Rect, pl: &fenkra_montagem::Placement, linhas: &[Vec<V3>], larg: f32, papel: Papel) {
    let est = crate::estilo::atual();
    for l in linhas {
        let pts: Vec<Pos2> = l.iter().filter_map(|q| projetar(cam, rect, pl.point(*q))).collect();
        if pts.len() < 2 {
            continue;
        }
        if let Some((cor, mais)) = est.halo(papel) {
            p.line(pts.clone(), Stroke::new(larg + mais, cor));
        }
        p.line(pts, Stroke::new(larg, est.cor(papel)));
    }
}

/// Seta que muda um valor ao longo de `ponta - base`. Devolve o valor novo, se foi arrastada.
fn alca(ui: &mut egui::Ui, id: &str, rect: Rect, cam: &Camera, base: V3, ponta: V3, valor: f64, cor: Color32) -> Option<f64> {
    let (a, b) = (projetar(cam, rect, base)?, projetar(cam, rect, ponta)?);
    let mm = (0..3).map(|k| (ponta[k] - base[k]).powi(2)).sum::<f64>().sqrt() as f32;
    let px_mm = (b - a).length() / mm.max(1e-6);
    if px_mm < 1e-3 || (b - a).length() < 1. {
        return None;
    }
    let dir = (b - a).normalized();
    let bico = b + dir * 30.;
    crate::gizmo::arrow(&ui.painter_at(rect), b + dir * RAIO, bico, cor);
    let r = ui.interact(Rect::from_center_size(bico, egui::vec2(24., 24.)), egui::Id::new(("fileira_alca", id)), Sense::drag());
    // etiqueta com o valor, só com o mouse na seta
    if r.hovered() || r.dragged() {
        let c = crate::estilo::atual().traco(Papel::Selecionado).cor;
        let et = crate::estilo::etiqueta_atual(c);
        let p = ui.painter_at(rect);
        let g = p.layout_no_wrap(format!("{} mm", fmt(valor)), egui::FontId::proportional(12.), et.texto);
        let q = Rect::from_min_size(bico + egui::vec2(12., -12.), egui::vec2(g.size().x + 16., 24.));
        p.rect(q, 4., et.fundo, Stroke::new(1., et.borda), egui::StrokeKind::Middle);
        p.galley(q.center() - g.size() / 2., g, et.texto);
    }
    if !r.dragged() {
        return None;
    }
    let passo = crate::ui_ext::passo_3d(ui, px_mm);
    let novo = valor + (r.drag_delta().dot(dir) / px_mm) as f64;
    // o resto do arrasto fica guardado para o passo não engolir movimento lento
    let chave = r.id.with("resto");
    let resto = ui.data(|d| d.get_temp::<f64>(chave)).unwrap_or(0.) + novo - valor;
    let anda = (resto / passo).trunc() * passo;
    ui.data_mut(|d| d.insert_temp(chave, resto - anda));
    (anda != 0.).then(|| ((valor + anda) * 1e4).round() / 1e4)
}

/// Face, guia, uma marca por prendedor e as setas. Clicar numa marca escolhe aquele prendedor.
pub fn overlay(app: &mut App, ui: &mut egui::Ui, rect: Rect, cam: &Camera) {
    if app.settings.bench != crate::settings::Bench::Montagem {
        return;
    }
    let Some(st) = app.asm.as_mut() else { return };
    let Some(mut e) = st.fileira.take() else { return };
    let mudou = quadro(st, &mut e, ui, rect, cam);
    if mudou {
        aplicar(st, &mut e);
    }
    st.fileira = Some(e);
}

fn quadro(st: &AsmState, e: &mut Estado, ui: &mut egui::Ui, rect: Rect, cam: &Camera) -> bool {
    let Some(pl) = st.asm.node(e.regra.comp).map(|n| n.placement).filter(|_| e.face) else { return false };
    let est = crate::estilo::atual();
    let p = ui.painter_at(rect);
    contorno(&p, cam, rect, &pl, &e.contorno_face, est.largura(Papel::Referencia, crate::estilo::Entidade::Face), Papel::Referencia);
    contorno(&p, cam, rect, &pl, &e.contorno_extras, est.largura(Papel::Referencia, crate::estilo::Entidade::Aresta), Papel::Referencia);
    contorno(&p, cam, rect, &pl, &e.contorno_guia, est.largura(Papel::Selecionado, crate::estilo::Entidade::Aresta), Papel::Selecionado);
    let Some(f) = e.id.and_then(|i| st.asm.fileira(i)) else { return false };
    let (cor, fraca) = (est.cor(Papel::Selecionado), ui.visuals().weak_text_color());
    let marcados = |erro: bool| -> std::collections::HashSet<(u16, u16)> { f.avisos.iter().filter(|a| a.erro == erro).flat_map(|a| a.pontos.iter().copied()).collect() };
    let (com_erro, com_aviso) = (marcados(true), marcados(false));
    let marcas = f.pontos.iter().map(|q| ((q.linha, q.pos), q.p, false)).chain(f.vagas.iter().map(|v| ((v.0, v.1), v.2, true)));
    for (k, q, pulado) in marcas {
        let Some(s) = projetar(cam, rect, pl.point(q)).filter(|s| rect.contains(*s)) else { continue };
        let r = ui.interact(Rect::from_center_size(s, egui::vec2(RAIO * 2.4, RAIO * 2.4)), egui::Id::new(("fileira_marca", k)), Sense::click());
        if pulado {
            let d = RAIO * 0.7;
            p.line_segment([s + egui::vec2(-d, -d), s + egui::vec2(d, d)], Stroke::new(1.5, fraca));
            p.line_segment([s + egui::vec2(-d, d), s + egui::vec2(d, -d)], Stroke::new(1.5, fraca));
        } else if com_erro.contains(&k) {
            // problema de verdade: marca cheia, para não depender só da cor
            p.circle_filled(s, RAIO - 1., crate::theme::st_err());
        } else if f.excecao(k.0, k.1).is_some() {
            // trocado: quadrado, para não depender só da cor
            p.rect_stroke(Rect::from_center_size(s, egui::Vec2::splat(RAIO * 2.)), 0., Stroke::new(1.5, cor), egui::StrokeKind::Middle);
        } else {
            p.circle_stroke(s, if r.hovered() { RAIO } else { RAIO - 1.5 }, Stroke::new(1.5, if com_aviso.contains(&k) { crate::theme::st_warn() } else { cor }));
        }
        if e.foco == Some(k) {
            p.circle_stroke(s, RAIO + 3., Stroke::new(2., cor));
        }
        if r.on_hover_text(tr("Clique para escolher só este prendedor.")).clicked() {
            e.foco = if e.foco == Some(k) { None } else { Some(k) };
        }
    }
    // setas: o passo sai do segundo da linha 1; a distância, do primeiro para dentro da face
    let da_linha: Vec<V3> = f.pontos.iter().filter(|q| q.linha == 0).map(|q| pl.point(q.p)).collect();
    let vars = st.asm.vars();
    let val = |s: &str| fenkra_core::expr::eval_str(s, &vars).ok();
    let mut mudou = false;
    if let (Divisao::Passo { passo, .. }, [a, b, ..]) = (&mut e.regra.divisao, da_linha.as_slice()) {
        if let Some(v) = val(passo).and_then(|v| alca(ui, "passo", rect, cam, *a, *b, v, cor)).filter(|v| *v > 0.) {
            *passo = fmt(v);
            mudou = true;
        }
    }
    if let Some(a) = da_linha.first() {
        // ponto da guia mais perto do primeiro prendedor: dele sai a distância
        let pe = e.contorno_guia.iter().flat_map(|l| l.windows(2)).map(|w| perto_do_segmento(*a, pl.point(w[0]), pl.point(w[1]))).min_by(|x, y| dist(*a, *x).total_cmp(&dist(*a, *y)));
        if let (Some(pe), Some(v)) = (pe.filter(|q| dist(*a, *q) > 0.1), val(&e.regra.distancia)) {
            if let Some(v) = alca(ui, "distancia", rect, cam, pe, *a, v, cor).filter(|v| *v >= 0.) {
                e.regra.distancia = fmt(v);
                mudou = true;
            }
        }
    }
    mudou
}

fn dist(a: V3, b: V3) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

fn perto_do_segmento(q: V3, a: V3, b: V3) -> V3 {
    let d = [0, 1, 2].map(|k| b[k] - a[k]);
    let l2: f64 = d.iter().map(|x| x * x).sum();
    let t = if l2 < 1e-18 { 0. } else { ((0..3).map(|k| (q[k] - a[k]) * d[k]).sum::<f64>() / l2).clamp(0., 1.) };
    [0, 1, 2].map(|k| a[k] + d[k] * t)
}

// ---------------------------------------------------------------- árvore

/// Linha da fileira na árvore: duplo clique abre o painel de novo.
pub fn linha_na_arvore(ui: &mut egui::Ui, st: &AsmState, f: &Fileira, act: &mut Option<(Id, u8)>, new_sel: &mut Option<Id>) {
    crate::tree_ui::marca(ui);
    let r = ui
        .horizontal(|ui| {
            ui.add(egui::Image::new(crate::icons::get("asm_fileira")).fit_to_exact_size(egui::vec2(14., 14.)));
            let mut t = RichText::new(format!("{}  ({} · {})", f.nome, f.tamanho, f.pontos.len())).small();
            if f.avisos.iter().any(|a| a.erro) {
                t = t.color(crate::theme::st_err());
            }
            ui.selectable_label(st.sel == Some(f.id), t)
        })
        .inner;
    if st.sel == Some(f.id) {
        crate::tree_ui::achar(r.rect);
    }
    if r.clicked() {
        *new_sel = Some(f.id);
    }
    if r.double_clicked() {
        *act = Some((f.id, ACAO_EDITAR));
    }
    let dica = f.avisos.iter().map(|a| crate::textos_fileira::mensagem(&a.texto)).chain([tr("Duplo clique abre a fileira de novo.").to_string()]).collect::<Vec<_>>().join("\n");
    r.on_hover_text(dica).context_menu(|ui| {
        if ui.button(tr("Editar fileira")).clicked() {
            *act = Some((f.id, ACAO_EDITAR));
            ui.close();
        }
        if ui.button(tr("🗑 Apagar   Del")).clicked() {
            *act = Some((f.id, ACAO_APAGAR));
            ui.close();
        }
    });
}

pub const ACAO_EDITAR: u8 = 43;
pub const ACAO_APAGAR: u8 = 44;

// ---------------------------------------------------------------- demonstração

const RAIO_DEMO: f64 = 500.;

/// Painel curvo: pedaço de um tubo com x > 0 e |y| ≤ 200, eixo Z.
fn painel_demo(r: f64, esp: f64, h: f64) -> fenkra_core::Document {
    use fenkra_core::{BoolOp, Document, Extent, Extrude, FeatureKind, OriginPlane, PlaneRef, PrimKind, Primitive, Sketch, SketchData};
    let mut d = Document::new("Painel");
    let xy = PlaneRef::Origin(OriginPlane::XY);
    for (raio, op) in [(r, BoolOp::Add), (r - esp, BoolOp::Cut)] {
        d.add_feature(FeatureKind::Primitive(Primitive { kind: PrimKind::Cilindro, plane: xy, a: raio.to_string(), b: h.to_string(), c: "0".into(), d: "0".into(), op }));
    }
    let mut n = 7_800_000u64;
    let mut al = || {
        n += 1;
        Id(n)
    };
    let mut s = SketchData::default();
    s.add_rect(&mut al, [1., -200.], [r + 10., 200.], false);
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: xy, data: s }));
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Intersect, extent: Extent::Blind(h.to_string()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
    d
}

/// Pele e reforço curvos, com a face e a borda y = −200 (de frente para a vista inicial) já escolhidas.
fn preparar_demo(st: &mut AsmState, h: f64, nervuras: bool) -> Option<Estado> {
    let dir = st.dir()?;
    let mut a = Assembly::new("Painel curvo");
    let mut ids = vec![];
    for (nome, arq, r, esp) in [("Pele", "demo_pele.fkp", RAIO_DEMO, 1.6), ("Reforço", "demo_reforco.fkp", RAIO_DEMO - 1.6, 2.)] {
        let _ = std::fs::write(dir.join(arq), painel_demo(r, esp, h).to_json());
        st.cache.forget(&dir.join(arq));
        let id = a.add_component(nome, NodeKind::Part { path: arq.into() }, Default::default(), None);
        if let Some(n) = a.node_mut(id) {
            n.fixed = true;
        }
        ids.push(id);
    }
    if nervuras {
        // duas nervuras de 16 mm de mesa, com o meio em z = 100 e 200
        let _ = std::fs::write(dir.join("demo_nervura.fkp"), painel_demo(RAIO_DEMO - 3.6, 2., 16.).to_json());
        st.cache.forget(&dir.join("demo_nervura.fkp"));
        for (nome, z) in [("Nervura 1", 92.), ("Nervura 2", 192.)] {
            let id = a.add_component(nome, NodeKind::Part { path: "demo_nervura.fkp".into() }, fenkra_montagem::Placement { origin: [0., 0., z], ..Default::default() }, None);
            if let Some(n) = a.node_mut(id) {
                n.fixed = true;
            }
            ids.push(id);
        }
    }
    st.asm = a;
    abrir(st, None).ok()?;
    let mut e = st.fileira.take()?;
    let lp = st.cache.get(&dir.join("demo_pele.fkp"), true).ok()?;
    let aresta = [(RAIO_DEMO * RAIO_DEMO - 200. * 200.).sqrt(), -200., h / 2.];
    let (face, viva) = releitura::face_maior_da_aresta(lp, aresta)?;
    e.regra.comp = ids[0];
    e.regra.apoio = face;
    e.regra.viva_apoio = viva;
    e.regra.guia = Guia::Arestas(vec![(aresta, releitura::viva_da_aresta(lp, aresta))]);
    (e.face, e.alvo) = (true, Alvo::Guia);
    Some(e)
}

/// `FENKRA_DEMO_ASM=fileira_estacoes`: duas nervuras como estações e a conferência ligada.
/// `FENKRA_DEMO_ASM=fileira|fileira_pino|fileira_parafuso|fileira_500|fileira_pronta|fileira_fim`: painel curvo com
/// duas linhas alternadas. `_pino` troca por pino com colar, `_500` põe 500 rebites, `_pronta` conclui e `_fim` rola o painel até o fim.
pub fn demo(st: &mut AsmState, nome: &str) {
    let muitos = nome == "fileira_500";
    let com_estacoes = nome == "fileira_estacoes";
    let Some(mut e) = preparar_demo(st, if muitos { 2600. } else { 300. }, com_estacoes) else { return };
    if com_estacoes {
        // as nervuras são as duas últimas peças da montagem
        let n = st.asm.nodes.len();
        for c in st.asm.nodes[n - 2..].iter().map(|n| n.id).collect::<Vec<_>>() {
            let _ = extra::alternar_estacao(&mut e.regra, c);
        }
        e.regra.acesso = Some(fileiras::Acesso { diametro: "13".into(), altura: "32".into(), cabeca: true, ponta: true });
    }
    let f = &mut e.regra;
    (f.distancia, f.folga_ini, f.folga_fim) = ("12".into(), "20".into(), "20".into());
    (f.linhas, f.entre_linhas, f.alternada) = ("2".into(), "16".into(), !muitos);
    // 500 furos por peça levam mais de um minuto: a demonstração mostra só os prendedores
    f.furar = !muitos;
    f.divisao = if muitos { Divisao::Quantidade { n: "250".into() } } else { Divisao::Passo { passo: "20".into(), centrar: true } };
    match nome {
        "fileira_pino" => {
            let id = servem().into_iter().filter(|x| x.tipo == TipoFixador::PinoComColar).max_by_key(|x| x.ilustrativo).map(|x| x.id.clone());
            f.trocar_familia(biblioteca::publica(), &id.unwrap_or_default());
        }
        "fileira_parafuso" => f.trocar_familia(biblioteca::publica(), "iso4762"),
        "fileira" | "fileira_fim" => {
            f.definir_excecao(0, 4, Some(Acao::Pular));
            f.definir_excecao(1, 6, Some(Acao::Trocar { familia: "an470".into(), tamanho: "AN470-5".into() }));
            e.foco = Some((1, 6));
        }
        _ => {}
    }
    reler(st, &mut e);
    aplicar(st, &mut e);
    st.dirty = true;
    e.mostrar_fim = nome == "fileira_fim";
    if nome == "fileira_pronta" || muitos {
        concluir(st, e);
    } else {
        st.fileira = Some(e);
    }
}

/// Passo da animação do tooltip: `q` de 0 a 1 fecha o passo da fileira de 40 para 20 mm.
pub fn midia(st: &mut AsmState, q: f64) {
    let Some(mut e) = st.fileira.take() else { return };
    let passo = fmt(((40. - 20. * q) * 2.).round() / 2.);
    if !matches!(&e.regra.divisao, Divisao::Passo { passo: p, .. } if *p == passo) {
        e.regra.divisao = Divisao::Passo { passo, centrar: true };
        aplicar(st, &mut e);
    }
    st.fileira = Some(e);
}

#[cfg(test)]
#[path = "asm_fileira_tests.rs"]
mod tests;
