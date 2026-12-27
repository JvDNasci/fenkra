// SPDX-License-Identifier: LGPL-2.1-or-later
//! Assistente de prendedores (B98): uma tabela com cada ponto da montagem, para trocar família,
//! tamanho, comprimento e pilha de uma vez, com um desfazer por alteração.
//!
//! A tabela lê as pilhas de `fenkra_montagem::pilhas` e manda nelas: cada mudança passa por
//! `pilhas::editar`, que refaz as peças. Linhas com o mesmo parafuso têm a mesma cor, e "aplicar aos
//! equivalentes" leva a mudança para todas elas. Escolher tamanho ou comprimento à mão desliga o
//! automático daquela linha, senão o recálculo seguinte desfaria a escolha.
//!
//! Ponto manual: com "Adicionar ponto" ligado, clicar numa face cria um prendedor ali, fora dos
//! furos. Na tabela ele mostra as coordenadas, e mudá-las move o prendedor.
//!
//! Fileira (B621): cada fileira é uma linha da tabela, com as mesmas colunas, e aberta ela lista os
//! pontos. A mudança na linha vale para todos; no ponto, só para ele. Os pontos dela não são `Pilha`
//! porque andam com a face sem restrição nem incógnita; quem os refaz é `fenkra_montagem::fileiras`.

use crate::app::{fmt, App};
use crate::asm_ui::AsmState;
use crate::i18n::tr;
use crate::paineis::{self, Encaixe, Painel};
use crate::picking::Pick;
use crate::render::Camera;
use eframe::egui::{self, Color32, Rect, RichText, Sense};
use fenkra_core::Id;
use fenkra_montagem::fileiras::{Acao as Excecao, Fileira};
use fenkra_montagem::fixadores::OpcoesFixadores;
use fenkra_montagem::pilhas::{self, Diagnostico, Nivel, Pilha, Recalculo};
use fenkra_montagem::V3;
use fenkra_solidos::biblioteca::{self, Familia, TipoFixador};
use glam::Vec3;

pub const PAINEL: &str = "fixadores_assistente";

#[derive(Default)]
pub struct Estado {
    /// linha aberta (o ponto escolhido na árvore ou na tabela)
    pub sel: Option<Id>,
    pub equivalentes: bool,
    /// o próximo clique numa face cria um ponto manual
    pub adicionando: bool,
    /// tamanho e comprimento do próximo ponto manual
    pub novo: (String, f64),
    /// primeiro passo do ponto manual: componente, posição e plano inicial (normal), já clicados
    pub posicao: Option<(Id, [f64; 3], [f64; 3])>,
    /// segundo passo: o que entra na pilha além do parafuso
    pub nova_arruela: bool,
    pub nova_porca: bool,
    /// ponto escolhido na fileira aberta: linha e posição
    pub ponto: Option<(u16, u16)>,
    /// a última mudança veio de um arrasto que ainda não terminou: segue no mesmo desfazer
    arrastando: bool,
}

/// Linhas da pilha do ponto novo, de cima para baixo: nome e se já está na pilha. O que ainda não
/// entrou aparece como "Clique para adicionar".
pub fn linhas_da_pilha(e: &Estado) -> [(&'static str, bool); 3] {
    [("Parafuso", true), ("Arruela", e.nova_arruela), ("Porca", e.nova_porca)]
}

/// Abre o assistente, na linha pedida, e já diagnostica.
pub fn abrir(st: &mut AsmState, sel: Option<Id>) {
    let antes = st.fixadores.take();
    let mut e = antes.unwrap_or(Estado { novo: ("M6".into(), 20.), ..Default::default() });
    e.sel = sel.or(e.sel);
    (e.ponto, e.adicionando) = (None, false);
    st.fixadores = Some(e);
    // com a caixa da fileira aberta, o passo de desfazer é o dela
    if st.fileira.is_none() {
        atualizar(st);
    }
}

/// Acerta as pilhas com os furos. Se algo muda, é um passo de desfazer só.
pub fn atualizar(st: &mut AsmState) -> Option<&Recalculo> {
    if st.asm.pilhas.is_empty() {
        st.pilhas_diag = Recalculo::default();
        return None;
    }
    let dir = st.dir()?;
    let antes = st.asm.clone();
    let r = pilhas::recalcular(&mut st.asm, &dir, &mut st.cache, biblioteca::publica());
    if st.asm != antes {
        st.undo.push(antes);
        st.redo.clear();
        st.modified = true;
        st.solve();
    }
    st.pilhas_diag = r;
    Some(&st.pilhas_diag)
}

/// Depois de mudar uma peça: o aviso que a pessoa precisa ver, se algum ponto não fecha.
pub fn apos_mudar_peca(st: &mut AsmState) -> Option<String> {
    let r = atualizar(st)?;
    let erros = r.diagnosticos.iter().filter(|d| d.nivel == Nivel::Erro).count();
    if erros > 0 {
        return Some(format!("{erros} {}", tr("prendedor(es) com problema: abra o assistente")));
    }
    (r.refeitas + r.removidas > 0).then(|| format!("{} {}", r.refeitas + r.removidas, tr("prendedor(es) acompanharam os furos")))
}

/// Aplica `f` às pilhas, com um desfazer, e guarda o diagnóstico.
fn mudar(st: &mut AsmState, ids: &[Id], f: impl Fn(&mut Pilha)) {
    let Some(dir) = st.dir() else { return };
    let antes = st.asm.clone();
    st.pilhas_diag = pilhas::editar(&mut st.asm, &dir, &mut st.cache, biblioteca::publica(), ids, f);
    // escolher o que já estava não gasta um desfazer
    if st.asm != antes {
        guardar(st, antes);
        st.solve();
    }
}

/// Põe `antes` na pilha de desfazer.
fn guardar(st: &mut AsmState, antes: fenkra_montagem::Assembly) {
    let agora = std::mem::replace(&mut st.asm, antes);
    st.push_undo();
    st.asm = agora;
}

/// Linhas que a mudança alcança: a própria e, se pedido, as equivalentes.
fn alcance(a: &fenkra_montagem::Assembly, id: Id, equivalentes: bool) -> Vec<Id> {
    let Some(p) = a.pilhas.iter().find(|p| p.id == id) else { return vec![] };
    a.pilhas.iter().filter(|q| q.id == id || (equivalentes && q.equivalente(p))).map(|q| q.id).collect()
}

/// Cor do grupo de equivalentes: a mesma para o mesmo parafuso, tirada das cores do tema.
fn cor_do_grupo(pilhas: &[Pilha], i: usize, v: &egui::Visuals) -> Color32 {
    let primeiro = pilhas.iter().position(|q| q.equivalente(&pilhas[i])).unwrap_or(i);
    let grupo = pilhas[..primeiro].iter().enumerate().filter(|(k, q)| pilhas.iter().position(|x| x.equivalente(q)) == Some(*k)).count();
    let base = [crate::theme::accent(v), crate::theme::st_ok(), crate::theme::st_warn(), v.hyperlink_color, v.text_color()];
    base[grupo % base.len()].gamma_multiply(if (grupo / base.len()) % 2 == 0 { 1. } else { 0.6 })
}

fn sinal(d: Option<&Diagnostico>) -> (&'static str, Color32) {
    match d.map(|x| x.nivel) {
        Some(Nivel::Erro) => ("✖", crate::theme::st_err()),
        Some(Nivel::Aviso) => ("⚠", crate::theme::st_warn()),
        _ => ("✔", crate::theme::st_ok()),
    }
}

enum Acao {
    Inserir,
    Familia(Id, String),
    Tamanho(Id, String),
    Comprimento(Id, f64),
    Arruela(Id, bool),
    Porca(Id, bool),
    Opcao(usize, bool),
    Engajamento(f64),
    RoscaAlem(f64),
    Mover(Id, V3),
    Apagar(Id),
    /// exceção de um ponto da fileira; `None` volta à regra dela
    Ponto(Id, (u16, u16), Option<Excecao>),
    /// abre a caixa da fileira, onde ficam as posições
    Posicoes(Id),
    Recalcular,
}

fn combo(ui: &mut egui::Ui, id: impl egui::AsIdSalt, atual: String, itens: Vec<(String, String)>) -> Option<String> {
    let mut novo = None;
    egui::ComboBox::from_id_salt(id).width(84.).selected_text(atual.clone()).show_ui(ui, |ui| {
        for (v, n) in itens {
            if ui.selectable_label(n == atual, n).clicked() {
                novo = Some(v);
            }
        }
    });
    novo
}

fn tabela(ui: &mut egui::Ui, st: &AsmState, e: &mut Estado, acao: &mut Option<Acao>) {
    let parafusos: Vec<&Familia> = biblioteca::familias().iter().filter(|f| TipoFixador::e_parafuso(f.tipo)).collect();
    let v = ui.visuals().clone();
    egui::Grid::new("fix_tabela").striped(true).num_columns(8).show(ui, |ui| {
        for t in ["", "Ponto", "Família", "Tamanho", "Comprimento", "Arruela", "Porca", ""] {
            ui.label(RichText::new(tr(t)).small().strong());
        }
        ui.end_row();
        // com a caixa da fileira aberta só ela aparece: Cancelar lá desfaz tudo o que se mudar aqui
        let em_edicao = st.fileira.as_ref().map(|f| f.id);
        for (i, p) in st.asm.pilhas.iter().enumerate().filter(|_| em_edicao.is_none()) {
            let (r, _) = ui.allocate_exact_size(egui::vec2(12., 12.), Sense::hover());
            ui.painter().circle_filled(r.center(), 5., cor_do_grupo(&st.asm.pilhas, i, &v));
            let nome = if p.manual { format!("{} ({})", st.asm.name_of(p.ancora.comp), tr("manual")) } else { st.asm.name_of(p.ancora.comp) };
            if ui.selectable_label(e.sel == Some(p.id), nome).clicked() {
                e.sel = Some(p.id);
            }
            let fam = biblioteca::publica().familia(&p.familia);
            if let Some(n) = combo(ui, (p.id, "fam"), fam.map_or(p.familia.clone(), |f| f.norma.clone()), parafusos.iter().map(|f| (f.id.clone(), f.norma.clone())).collect()) {
                *acao = Some(Acao::Familia(p.id, n));
            }
            let tamanhos: Vec<(String, String)> = fam.map(|f| f.tamanhos.iter().map(|t| (t.designacao.clone(), t.designacao.clone())).collect()).unwrap_or_default();
            if let Some(n) = combo(ui, (p.id, "tam"), p.tamanho.clone(), tamanhos) {
                *acao = Some(Acao::Tamanho(p.id, n));
            }
            let serie: Vec<f64> = fam.and_then(|f| f.tamanho(&p.tamanho).map(|t| f.comprimentos_de(t))).unwrap_or_default();
            if let Some(n) = combo(ui, (p.id, "len"), fmt(p.comprimento), serie.iter().map(|l| (l.to_string(), fmt(*l))).collect()) {
                if let Ok(l) = n.parse() {
                    *acao = Some(Acao::Comprimento(p.id, l));
                }
            }
            let mut a = p.arruela;
            if ui.checkbox(&mut a, "").changed() {
                *acao = Some(Acao::Arruela(p.id, a));
            }
            let mut n = p.porca;
            if ui.checkbox(&mut n, "").changed() {
                *acao = Some(Acao::Porca(p.id, n));
            }
            let d = st.pilhas_diag.de(p.id);
            let (s, c) = sinal(d);
            let r = ui.label(RichText::new(s).color(c));
            if let Some(t) = d.map(|d| d.texto.as_str()).filter(|t| !t.is_empty()) {
                r.on_hover_text(crate::textos_fileira::mensagem(t));
            }
            ui.end_row();
        }
        for f in st.asm.fileiras.iter().filter(|f| em_edicao.is_none_or(|x| x == Some(f.id))) {
            linha_da_fileira(ui, f, e, acao);
        }
    });
}

/// Famílias da fileira como itens de lista: rebites, pinos com colar e parafusos.
fn familias_da_fileira() -> Vec<(String, String)> {
    crate::asm_fileira::servem().into_iter().map(|f| (f.id.clone(), f.norma.clone())).collect()
}

fn norma(id: &str) -> String {
    biblioteca::publica().familia(id).map_or(id.to_string(), |f| f.norma.clone())
}

fn tamanhos_de(id: &str) -> Vec<(String, String)> {
    let f = biblioteca::publica().familia(id);
    f.map(|f| f.tamanhos.iter().filter(|t| t.bloqueado.is_none() && t.diametro_nominal().is_some()).map(|t| (t.designacao.clone(), t.designacao.clone())).collect()).unwrap_or_default()
}

/// Pior estado dos avisos que tocam `ponto` (ou a fileira toda) e os textos deles.
fn estado_da_fileira(f: &Fileira, ponto: Option<(u16, u16)>) -> (&'static str, Color32, String) {
    let meus: Vec<_> = f.avisos.iter().filter(|a| ponto.is_none_or(|p| a.pontos.contains(&p))).collect();
    let texto = meus.iter().map(|a| crate::textos_fileira::mensagem(&a.texto)).collect::<Vec<_>>().join("\n");
    match (meus.iter().any(|a| a.erro), meus.is_empty()) {
        (true, _) => ("✖", crate::theme::st_err(), texto),
        (_, false) => ("⚠", crate::theme::st_warn(), texto),
        _ => ("✔", crate::theme::st_ok(), texto),
    }
}

/// A fileira na tabela: uma linha para todos os pontos, com as mesmas colunas da pilha.
fn linha_da_fileira(ui: &mut egui::Ui, f: &Fileira, e: &mut Estado, acao: &mut Option<Acao>) {
    ui.add(egui::Image::new(crate::icons::get("asm_fileira")).fit_to_exact_size(egui::vec2(14., 14.)));
    if ui.selectable_label(e.sel == Some(f.id), format!("{} ({})", f.nome, f.pontos.len())).clicked() {
        (e.sel, e.ponto) = (Some(f.id), None);
    }
    if let Some(n) = combo(ui, (f.id, "fam"), norma(&f.familia), familias_da_fileira()) {
        *acao = Some(Acao::Familia(f.id, n));
    }
    if let Some(n) = combo(ui, (f.id, "tam"), f.tamanho.clone(), tamanhos_de(&f.familia)) {
        *acao = Some(Acao::Tamanho(f.id, n));
    }
    let fam = biblioteca::publica().familia(&f.familia);
    // sem valor preso, cada ponto tira o comprimento da pega dele
    let auto = tr("automático").to_string();
    let serie = fam.and_then(|x| x.tamanho(&f.tamanho).map(|t| x.comprimentos_de(t))).unwrap_or_default();
    let itens = std::iter::once((String::new(), auto.clone())).chain(serie.iter().map(|l| (l.to_string(), fmt(*l)))).collect();
    if let Some(n) = combo(ui, (f.id, "len"), f.comprimento.map_or(auto, fmt), itens) {
        *acao = Some(Acao::Comprimento(f.id, n.parse().unwrap_or(0.)));
    }
    let parafuso = fam.is_some_and(|x| x.tipo.e_parafuso());
    let (mut a, mut p) = f.tem_na_pilha();
    if ui.add_enabled(parafuso, egui::Checkbox::without_text(&mut a)).changed() {
        *acao = Some(Acao::Arruela(f.id, a));
    }
    if ui.add_enabled(parafuso, egui::Checkbox::without_text(&mut p)).changed() {
        *acao = Some(Acao::Porca(f.id, p));
    }
    let (s, c, t) = estado_da_fileira(f, None);
    let r = ui.label(RichText::new(s).color(c));
    if !t.is_empty() {
        r.on_hover_text(t);
    }
    ui.end_row();
}

/// A fileira aberta: avisos por extenso e os pontos, cada um com família e tamanho próprios.
fn fileira_aberta(ui: &mut egui::Ui, st: &AsmState, f: &Fileira, e: &mut Estado, acao: &mut Option<Acao>) {
    ui.separator();
    ui.label(RichText::new(format!("{} · {} {}", f.nome, f.pontos.len(), tr("prendedores"))).strong());
    if biblioteca::publica().familia(&f.familia).is_some_and(|x| x.ilustrativo) {
        ui.add(egui::Label::new(RichText::new(tr("Medidas de exemplo: confira com o fabricante antes de usar.")).small().color(crate::theme::st_warn())).wrap());
    }
    for a in &f.avisos {
        let (s, c) = if a.erro { ("✖", crate::theme::st_err()) } else { ("⚠", crate::theme::st_warn()) };
        ui.add(egui::Label::new(RichText::new(format!("{s} {}", crate::textos_fileira::mensagem(&a.texto))).small().color(c)).wrap());
    }
    ui.horizontal(|ui| {
        if st.fileira.is_none() {
            if ui.button(tr("Editar fileira")).on_hover_text(tr("Guia, passo, linhas e furos.")).clicked() {
                *acao = Some(Acao::Posicoes(f.id));
            }
            if ui.button(tr("Apagar fileira")).on_hover_text(tr("Tira todos os prendedores dela e os furos.")).clicked() {
                *acao = Some(Acao::Apagar(f.id));
            }
        }
    });
    // postos e pulados, na ordem da guia
    let mut chaves: Vec<(u16, u16)> = f.pontos.iter().map(|p| (p.linha, p.pos)).chain(f.vagas.iter().map(|v| (v.0, v.1))).collect();
    chaves.sort_unstable();
    let altura = ui.spacing().interact_size.y.max(24.);
    egui::ScrollArea::vertical().id_salt(("fix_pontos", f.id)).max_height(190.).auto_shrink([false, true]).show_rows(ui, altura, chaves.len(), |ui, faixa| {
        for k in &chaves[faixa] {
            ui.horizontal(|ui| {
                ui.set_height(altura);
                ponto_da_fileira(ui, f, *k, e, acao);
            });
        }
    });
}

fn ponto_da_fileira(ui: &mut egui::Ui, f: &Fileira, k: (u16, u16), e: &mut Estado, acao: &mut Option<Acao>) {
    if ui.selectable_label(e.ponto == Some(k), fenkra_montagem::fileiras::rotulo(k.0, k.1)).clicked() {
        e.ponto = Some(k);
    }
    let volta = |ui: &mut egui::Ui, acao: &mut Option<Acao>| {
        if ui.small_button("↺").on_hover_text(tr("Volta este prendedor à regra da fileira.")).clicked() {
            *acao = Some(Acao::Ponto(f.id, k, None));
        }
    };
    let Some(p) = f.pontos.iter().find(|p| (p.linha, p.pos) == k) else {
        ui.label(RichText::new(tr("pulado")).weak());
        return volta(ui, acao);
    };
    let trocar = |familia: &str, tamanho: &str| {
        // igual à regra não é exceção
        let x = (familia, tamanho) != (f.familia.as_str(), f.tamanho.as_str());
        Some(Acao::Ponto(f.id, k, x.then(|| Excecao::Trocar { familia: familia.into(), tamanho: tamanho.into() })))
    };
    if let Some(n) = combo(ui, (f.id, k, "fam"), norma(&p.familia), familias_da_fileira()) {
        // o tamanho novo é o de diâmetro mais perto do que está
        if let Some(t) = biblioteca::publica().familia(&n).and_then(|x| fenkra_montagem::fileiras::tamanho_perto(x, p.corpo)) {
            *acao = trocar(&n, &t.designacao);
        }
    }
    if let Some(n) = combo(ui, (f.id, k, "tam"), p.tamanho.clone(), tamanhos_de(&p.familia)) {
        *acao = trocar(&p.familia, &n);
    }
    ui.label(format!("L {}", fmt(p.comprimento))).on_hover_text(format!("{} {} mm", tr("pega"), fmt((p.pega() * 100.).round() / 100.)));
    let (s, c, t) = estado_da_fileira(f, Some(k));
    let r = ui.label(RichText::new(s).color(c));
    if !t.is_empty() {
        r.on_hover_text(t);
    }
    if f.excecao(k.0, k.1).is_some() {
        volta(ui, acao);
    } else if ui.small_button("✖").on_hover_text(tr("Tira este prendedor e o furo dele.")).clicked() {
        *acao = Some(Acao::Ponto(f.id, k, Some(Excecao::Pular)));
    }
}

fn linha_aberta(ui: &mut egui::Ui, st: &AsmState, e: &mut Estado, acao: &mut Option<Acao>) {
    if let Some(f) = e.sel.and_then(|id| st.asm.fileira(id)) {
        return fileira_aberta(ui, st, f, e, acao);
    }
    if st.fileira.is_some() {
        return;
    }
    let Some(p) = e.sel.and_then(|id| st.asm.pilhas.iter().find(|p| p.id == id)) else { return };
    ui.separator();
    ui.label(RichText::new(format!("{} · {}", p.rotulo(), st.asm.name_of(p.ancora.comp))).strong());
    if let Some(d) = st.pilhas_diag.de(p.id).filter(|d| !d.texto.is_empty()) {
        ui.label(RichText::new(crate::textos_fileira::mensagem(&d.texto)).color(sinal(Some(d)).1));
    }
    if p.manual {
        let mut q = p.ancora.pos;
        let mut mudou = false;
        ui.horizontal(|ui| {
            for (k, l) in ["X", "Y", "Z"].into_iter().enumerate() {
                mudou |= ui.add(crate::ui_ext::dv(&mut q[k]).speed(0.5).prefix(format!("{l} ")).dica(tr("Mover o ponto move o prendedor."))).changed();
            }
        });
        if mudou {
            *acao = Some(Acao::Mover(p.id, q));
        }
    }
    if ui.button(tr("Apagar prendedor")).on_hover_text(tr("Tira o parafuso, as arruelas e a porca deste ponto.")).clicked() {
        *acao = Some(Acao::Apagar(p.id));
    }
}

fn opcoes(ui: &mut egui::Ui, st: &AsmState, acao: &mut Option<Acao>) {
    let auto: Vec<&Pilha> = st.asm.pilhas.iter().filter(|p| !p.manual).collect();
    let itens: [(&str, &str, fn(&Pilha) -> bool); 3] = [
        ("Seguir o diâmetro do furo", "O tamanho vem do furo: mudar o furo troca o parafuso.", |p| p.seguir_furo),
        ("Atualizar o comprimento", "Quando a pilha muda, o comprimento volta a sair da pega e da série.", |p| p.atualizar_comprimento),
        ("Trocar arruela e porca junto", "Arruela e porca acompanham o tamanho do parafuso.", |p| p.trocar_junto),
    ];
    for (k, (t, dica, ler)) in itens.into_iter().enumerate() {
        let mut v = !auto.is_empty() && auto.iter().all(|p| ler(p));
        if ui.checkbox(&mut v, tr(t)).on_hover_text(tr(dica)).changed() {
            *acao = Some(Acao::Opcao(k, v));
        }
    }
    let mut g = auto.first().map_or(fenkra_montagem::fixadores::ENGAJAMENTO_PADRAO, |p| p.engajamento);
    let r = ui.add(crate::ui_ext::dv(&mut g).speed(0.05).range(0.1..=5.).suffix(" × d").rotulo(tr("Engajamento mínimo de rosca")).dica(tr("Em furo roscado, quanto do parafuso precisa entrar na rosca, em múltiplos do diâmetro.")));
    if r.changed() {
        *acao = Some(Acao::Engajamento(g));
    }
    let mut a = auto.first().map_or(fenkra_montagem::fixadores::ROSCA_ALEM_PORCA_PADRAO, |p| p.rosca_alem_porca);
    let r = ui.add(crate::ui_ext::dv(&mut a).speed(0.1).range(0.0..=10.).suffix(" × passo").rotulo(tr("Rosca além da porca")).dica(tr("Quantos passos de rosca devem sobrar depois da porca. O comprimento sai do próximo valor da série que cobre pega, arruelas, porca e essa sobra.")));
    if r.changed() {
        *acao = Some(Acao::RoscaAlem(a));
    }
}

/// Painel do assistente.
pub fn painel(app: &mut App, ctx: &egui::Context, area: Rect) {
    if app.settings.bench != crate::settings::Bench::Montagem {
        return;
    }
    let Some(st) = app.asm.as_mut() else { return };
    let Some(mut e) = st.fixadores.take() else { return };
    if let Some(k) = st.fileira.as_ref().map(|f| f.foco) {
        e.ponto = k;
    }
    let cfg = Painel { nome: PAINEL.into(), titulo: tr("Assistente de prendedores").to_string(), padrao: paineis::ao_lado_da_arvore(area), largura: 560., redimensiona: true };
    let posicao = app.settings.painel(PAINEL, Encaixe::Esquerda);
    let (mut acao, mut fechar) = (None, false);
    let saida = paineis::mostrar(ctx, area, &cfg, posicao, |ui| {
        fechar = crate::app::done_bar(ui);
        if st.asm.pilhas.is_empty() && st.asm.fileiras.is_empty() {
            ui.label(RichText::new(tr("Nenhum prendedor nesta montagem: preencha os furos ou adicione um ponto.")).weak());
        }
        egui::ScrollArea::vertical().max_height(320.).auto_shrink([false, true]).show(ui, |ui| tabela(ui, st, &mut e, &mut acao));
        linha_aberta(ui, st, &mut e, &mut acao);
        // o resto é das pilhas soltas: com a caixa da fileira aberta por baixo, fica para depois dela
        if st.fileira.is_some() {
            return;
        }
        ui.separator();
        ui.checkbox(&mut e.equivalentes, tr("Aplicar aos equivalentes")).on_hover_text(tr("A mudança vale para todas as linhas da mesma cor."));
        opcoes(ui, st, &mut acao);
        ui.horizontal(|ui| {
            if ui.button(tr("Recalcular")).on_hover_text(tr("Confere todos os pontos com os furos de agora.")).clicked() {
                acao = Some(Acao::Recalcular);
            }
        });
        ordem_guiada(ui, &mut e, &mut acao);
    });
    if let Some(p) = saida.movido {
        app.settings.guardar_painel(PAINEL, p);
    }
    if fechar {
        st.fantasma_novo = true;
        return;
    }
    // a marca clicada na vista e a linha da lista são a mesma escolha
    if let Some(f) = st.fileira.as_mut() {
        f.foco = e.ponto;
    }
    let mut erro = None;
    let segurando = ctx.input(|i| i.pointer.any_down()) || ctx.egui_wants_keyboard_input();
    match acao {
        Some(Acao::Inserir) => erro = inserir(st, &mut e).err().map(|m| crate::i18n::tr_msg(&m).to_string()),
        // a caixa da fileira toma o lugar desta
        Some(Acao::Posicoes(id)) => match crate::asm_fileira::abrir(st, Some(id)) {
            Ok(()) => return,
            Err(m) => erro = Some(crate::i18n::tr_msg(&m).to_string()),
        },
        Some(a) => aplicar_junto(st, &mut e, a, segurando),
        None => e.arrastando &= segurando,
    }
    st.fixadores = Some(e);
    if let Some(m) = erro {
        app.toast(m, true);
    }
}

/// Ponto novo em ordem: primeiro a posição e o plano inicial, depois a pilha, linha por linha.
fn ordem_guiada(ui: &mut egui::Ui, e: &mut Estado, acao: &mut Option<Acao>) {
    ui.separator();
    ui.label(RichText::new(tr("Novo ponto")).strong()).on_hover_text(tr("Modo manual: o prendedor fica no ponto clicado e o automático não mexe nele."));
    ui.label(RichText::new(format!("1. {}", tr("Posição e plano inicial"))).small());
    match e.posicao {
        Some((_, p, _)) => {
            ui.horizontal(|ui| {
                ui.label(crate::app::p3(p, 1));
                if ui.small_button(tr("Trocar")).clicked() {
                    e.posicao = None;
                    e.adicionando = true;
                }
            });
        }
        None => {
            let t = if e.adicionando { tr("Clique numa face…") } else { tr("Clique para adicionar") };
            if ui.selectable_label(e.adicionando, t).clicked() {
                e.adicionando = !e.adicionando;
            }
        }
    }
    ui.add_enabled_ui(e.posicao.is_some(), |ui| {
        ui.label(RichText::new(format!("2. {}", tr("Pilha"))).small());
        for (i, (nome, tem)) in linhas_da_pilha(e).into_iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(tr(nome));
                if i == 0 {
                    ui.label(format!("{} × {}", e.novo.0, crate::app::fmt(e.novo.1)));
                    return;
                }
                let t = if tem { tr("Tirar") } else { tr("Clique para adicionar") };
                if ui.selectable_label(tem, t).clicked() {
                    let v = if i == 1 { &mut e.nova_arruela } else { &mut e.nova_porca };
                    *v = !*v;
                }
            });
        }
        if ui.button(tr("Inserir prendedor")).clicked() {
            *acao = Some(Acao::Inserir);
        }
    });
}

/// Aplica a mudança; um arrasto inteiro (ou um número digitado) fica num desfazer só.
fn aplicar_junto(st: &mut AsmState, e: &mut Estado, a: Acao, segurando: bool) {
    let continua = matches!(a, Acao::Engajamento(_) | Acao::RoscaAlem(_) | Acao::Mover(..));
    let n = st.undo.len();
    aplicar(st, e, a);
    if continua && e.arrastando && st.undo.len() > n {
        st.undo.pop();
    }
    e.arrastando = continua && segurando;
}

/// Mudança na linha de uma fileira ou num ponto dela.
fn na_fileira(st: &mut AsmState, id: Id, a: Acao) {
    if matches!(a, Acao::Apagar(_)) {
        st.push_undo();
        st.asm.delete(id);
        return st.solve();
    }
    crate::asm_fileira::editar_regra(st, id, |r| match a {
        Acao::Familia(_, n) => r.trocar_familia(biblioteca::publica(), &n),
        Acao::Tamanho(_, t) => (r.tamanho, r.comprimento) = (t, None),
        Acao::Comprimento(_, l) => r.comprimento = (l > 0.).then_some(l),
        Acao::Arruela(_, v) => r.definir_pilha(v, r.tem_na_pilha().1),
        Acao::Porca(_, v) => r.definir_pilha(r.tem_na_pilha().0, v),
        Acao::Ponto(_, (l, p), x) => r.definir_excecao(l, p, x),
        _ => {}
    });
}

fn aplicar(st: &mut AsmState, e: &Estado, a: Acao) {
    let alvo = match &a {
        Acao::Familia(id, _) | Acao::Tamanho(id, _) | Acao::Comprimento(id, _) | Acao::Arruela(id, _) | Acao::Porca(id, _) | Acao::Ponto(id, ..) | Acao::Apagar(id) => Some(*id),
        _ => None,
    };
    if let Some(id) = alvo.filter(|id| st.asm.fileira(*id).is_some()) {
        return na_fileira(st, id, a);
    }
    let eq = e.equivalentes;
    let todas: Vec<Id> = st.asm.pilhas.iter().filter(|p| !p.manual).map(|p| p.id).collect();
    match a {
        Acao::Familia(id, f) => {
            let ids = alcance(&st.asm, id, eq);
            mudar(st, &ids, move |p| p.familia = f.clone());
        }
        Acao::Tamanho(id, t) => {
            let ids = alcance(&st.asm, id, eq);
            mudar(st, &ids, move |p| {
                p.tamanho = t.clone();
                p.seguir_furo = false;
            });
        }
        Acao::Comprimento(id, l) => {
            let ids = alcance(&st.asm, id, eq);
            mudar(st, &ids, move |p| {
                p.comprimento = l;
                p.atualizar_comprimento = false;
            });
        }
        Acao::Arruela(id, v) => {
            let ids = alcance(&st.asm, id, eq);
            mudar(st, &ids, move |p| p.arruela = v);
        }
        Acao::Porca(id, v) => {
            let ids = alcance(&st.asm, id, eq);
            mudar(st, &ids, move |p| p.porca = v);
        }
        Acao::Opcao(k, v) => mudar(st, &todas, move |p| match k {
            0 => p.seguir_furo = v,
            1 => p.atualizar_comprimento = v,
            _ => p.trocar_junto = v,
        }),
        Acao::Engajamento(g) => mudar(st, &todas, move |p| p.engajamento = g),
        Acao::RoscaAlem(a) => mudar(st, &todas, move |p| p.rosca_alem_porca = a),
        // o ponto muda e a pega é medida de novo no lugar novo
        Acao::Mover(id, q) => mudar(st, &[id], move |p| {
            if p.manual {
                p.ancora.pos = q;
            }
        }),
        Acao::Apagar(id) => {
            st.push_undo();
            pilhas::apagar(&mut st.asm, id);
            st.solve();
        }
        Acao::Inserir | Acao::Ponto(..) | Acao::Posicoes(_) => {}
        Acao::Recalcular => {
            atualizar(st);
        }
    }
}

/// Cria o ponto manual na face clicada.
fn adicionar(st: &mut AsmState, e: &mut Estado, p: Pick) -> Result<(), String> {
    let Pick::Face { body, point, normal, .. } = p else { return Err("clique numa face".into()) };
    let comp = st.comp_de(body).ok_or("componente não encontrado")?;
    let pl = st.asm.node(comp).ok_or("componente não encontrado")?.placement;
    let dir = st.dir().ok_or("salve a montagem antes: as peças dos fixadores são gravadas na pasta dela")?;
    let local = pl.to_local(point.map(|v| v as f64));
    let n = pl.inverse().dir(normal.map(|v| -v as f64));
    e.posicao = Some((comp, local, n));
    e.adicionando = false;
    Ok(())
}

/// Segundo passo pronto: cria o prendedor na posição escolhida, com a pilha montada.
fn inserir(st: &mut AsmState, e: &mut Estado) -> Result<(), String> {
    let (comp, local, n) = e.posicao.ok_or("clique numa face")?;
    let dir = st.dir().ok_or("salve a montagem antes: as peças dos fixadores são gravadas na pasta dela")?;
    let op = OpcoesFixadores { arruela: e.nova_arruela, porca: e.nova_porca, ..Default::default() };
    let antes = st.asm.clone();
    let id = match pilhas::adicionar_manual(&mut st.asm, &dir, biblioteca::publica(), comp, local, n, &op.familia_parafuso.clone(), &e.novo.0, e.novo.1, &op, 0.) {
        Ok(id) => id,
        Err(m) => {
            // a linha entra antes de ser medida: sem isto ela ficava na tabela sem peça nenhuma
            st.asm = antes;
            return Err(m);
        }
    };
    // a pega sai das peças que o eixo cruza: com zero, a porca ficava dentro da chapa
    st.pilhas_diag = pilhas::editar(&mut st.asm, &dir, &mut st.cache, biblioteca::publica(), &[id], |p| p.pega_auto = true);
    guardar(st, antes);
    e.sel = Some(id);
    e.posicao = None;
    st.solve();
    Ok(())
}

pub fn apos_viewport(app: &mut App) -> bool {
    if !app.asm.as_ref().and_then(|s| s.fixadores.as_ref()).is_some_and(|e| e.adicionando) {
        return false;
    }
    let picks = std::mem::take(&mut app.picks);
    let st = app.asm.as_mut().expect("montagem aberta");
    let Some(mut e) = st.fixadores.take() else { return true };
    let aviso = picks.into_iter().next_back().and_then(|p| adicionar(st, &mut e, p).err());
    st.fixadores = Some(e);
    if let Some(m) = aviso {
        app.toast(crate::i18n::tr_msg(&m).to_string(), true);
    }
    true
}

/// Marca de cada ponto na vista: a cor diz o estado, e o ponto com problema mostra o motivo.
pub fn overlay(app: &App, ui: &mut egui::Ui, rect: Rect, cam: &Camera) {
    let Some(st) = app.asm.as_ref().filter(|s| s.fixadores.is_some()) else { return };
    let painter = ui.painter_at(rect);
    for p in &st.asm.pilhas {
        let Some(n) = st.asm.node(p.ancora.comp) else { continue };
        let q = n.placement.point(p.ancora.pos);
        let Some(s) = cam.project(rect, Vec3::new(q[0] as f32, q[1] as f32, q[2] as f32)) else { continue };
        let d = st.pilhas_diag.de(p.id);
        let (_, c) = sinal(d);
        painter.circle_filled(s, 5., c);
        if let Some(d) = d.filter(|d| d.nivel == Nivel::Erro) {
            // furos vizinhos com problema: cada aviso acha o lugar dele, sem cobrir o do lado
            let g = painter.layout_no_wrap(crate::textos_fileira::mensagem(&d.texto).to_string(), egui::FontId::proportional(12.), c);
            let lr = Rect::from_min_size(s + egui::vec2(10., -10. - g.size().y), g.size());
            painter.galley(crate::chapa_manip_ui::reserva_rotulo_em(ui.ctx(), lr, rect).min, g, c);
        }
    }
    // a caixa da fileira aberta já desenha as marcas dela
    let Some(e) = st.fixadores.as_ref().filter(|_| st.fileira.is_none()) else { return };
    for f in &st.asm.fileiras {
        let Some(n) = st.asm.node(f.comp) else { continue };
        let mut ruins: std::collections::HashMap<(u16, u16), bool> = Default::default();
        for (k, erro) in f.avisos.iter().flat_map(|a| a.pontos.iter().map(|k| (*k, a.erro))) {
            *ruins.entry(k).or_insert(false) |= erro;
        }
        for p in &f.pontos {
            let q = n.placement.point(p.p);
            let Some(s) = cam.project(rect, Vec3::new(q[0] as f32, q[1] as f32, q[2] as f32)) else { continue };
            let k = (p.linha, p.pos);
            let c = match ruins.get(&k) {
                Some(true) => crate::theme::st_err(),
                Some(false) => crate::theme::st_warn(),
                None => crate::theme::st_ok(),
            };
            let escolhido = e.sel == Some(f.id) && e.ponto == Some(k);
            painter.circle_filled(s, if escolhido { 7. } else { 4. }, c);
        }
    }
}

/// `FENKRA_DEMO_ASM=fixadores_fileira` e `fixadores_fileira_parafuso`: o assistente numa fileira pronta,
/// com um ponto trocado; na de parafusos o comprimento foi preso curto de propósito, para o erro aparecer.
pub fn demo_fileira(st: &mut AsmState, nome: &str) {
    crate::asm_fileira::demo(st, "fileira_pronta");
    let Some(id) = st.asm.fileiras.first().map(|f| f.id) else { return };
    abrir(st, Some(id));
    let e = Estado::default();
    if nome.ends_with("parafuso") {
        aplicar(st, &e, Acao::Familia(id, "iso4762".into()));
        aplicar(st, &e, Acao::Comprimento(id, 6.));
    }
    aplicar(st, &e, Acao::Ponto(id, (0, 4), Some(Excecao::Trocar { familia: "an470".into(), tamanho: "AN470-5".into() })));
    if let Some(x) = st.fixadores.as_mut() {
        x.ponto = Some((0, 4));
    }
}

/// `FENKRA_DEMO_ASM=fixadores`: duas placas furadas, pilhas de dois tamanhos e um erro de pega.
pub fn demo(st: &mut AsmState) {
    let Some(dir) = st.dir() else { return };
    let ids: Vec<Id> = st.asm.nodes.iter().filter(|n| !matches!(n.kind, fenkra_montagem::NodeKind::Group)).map(|n| n.id).collect();
    st.asm.node_mut(ids[1]).map(|n| n.placement.origin = [0., 0., 12.]);
    let mut op = OpcoesFixadores::default();
    op.folga = 1;
    let _ = fenkra_montagem::preencher_furos(&mut st.asm, Some(&dir), &mut st.cache, &op);
    let _ = pilhas::adicionar_manual(&mut st.asm, &dir, biblioteca::publica(), ids[1], [10., 10., 12.], [0., 0., -1.], "iso4762", "M5", 16., &OpcoesFixadores { porca: false, ..Default::default() }, 0.);
    st.solve();
    abrir(st, None);
    if let Some(p) = st.asm.pilhas.first().map(|p| p.id) {
        mudar(st, &[p], |p| {
            p.comprimento = 16.;
            p.atualizar_comprimento = false;
        });
        if let Some(e) = st.fixadores.as_mut() {
            e.sel = Some(p);
            e.posicao = Some((ids[1], [10., 10., 12.], [0., 0., -1.]));
            e.nova_arruela = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pilha_nova_comeca_so_com_o_parafuso_e_as_linhas_pedem_clique() {
        let mut e = Estado::default();
        assert_eq!(linhas_da_pilha(&e).map(|l| l.1), [true, false, false]);
        e.nova_porca = true;
        assert_eq!(linhas_da_pilha(&e).map(|l| l.1), [true, false, true]);
    }
    use fenkra_montagem::{Assembly, NodeKind, Placement};
    use fenkra_core::{sketch::Curve, BoolOp, Document, Extent, Extrude, FeatureKind, Hole, HoleKind, OriginPlane, PlaneRef, Sketch, SketchData};
    use std::path::PathBuf;

    fn placa(d: f64, pontos: &[[f64; 2]]) -> Document {
        let mut doc = Document::new("Placa");
        let mut n = 7_400_000u64;
        let mut al = || {
            n += 1;
            Id(n)
        };
        let mut base = SketchData::default();
        base.add_rect(&mut al, [-30., -30.], [30., 30.], false);
        let sb = doc.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data: base }));
        doc.add_feature(FeatureKind::Extrude(Extrude { sketch: sb, op: BoolOp::Add, extent: Extent::Blind("8".into()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
        let topo = doc.add_offset_plane(PlaneRef::Origin(OriginPlane::XY), "8");
        let mut c = SketchData::default();
        for q in pontos {
            let p = c.add_point(&mut al, q[0], q[1]);
            c.add_curve(&mut al, Curve::Point { p }, false);
        }
        let sc = doc.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Datum(topo), data: c }));
        doc.add_feature(FeatureKind::Hole(Hole { sketch: sc, kind: HoleKind::Simples, diameter: d.to_string(), depth: Extent::ThroughAll, thread: None, thread_modeled: false, standard: None, points: vec![], dir: None, reverse: false, tip: None, taper: "0".into(), left_hand: false, extra: Default::default() }));
        doc
    }

    fn conjunto(nome: &str, pontos: &[[f64; 2]]) -> (AsmState, PathBuf) {
        let d = std::env::temp_dir().join(format!("fenkra_assist_{nome}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.fkp"), placa(6.6, pontos).to_json()).unwrap();
        let mut a = Assembly::new("t");
        a.add_component("A", NodeKind::Part { path: "a.fkp".into() }, Placement { origin: [0., 0., 8.], ..Default::default() }, None);
        a.add_component("B", NodeKind::Part { path: "a.fkp".into() }, Placement::default(), None);
        let mut st = AsmState::new(a, Some(d.join("c.fka")));
        fenkra_montagem::preencher_furos(&mut st.asm, Some(&d), &mut st.cache, &OpcoesFixadores::default()).unwrap();
        (st, d)
    }

    #[test]
    fn mudar_o_furo_de_m6_para_m8_com_a_peca_salva_e_um_desfazer() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let (mut st, d) = conjunto("m8", &[[0., 0.]]);
        std::fs::write(d.join("a.fkp"), placa(9., &[[0., 0.]]).to_json()).unwrap();
        st.cache.forget(&d.join("a.fkp"));
        let aviso = apos_mudar_peca(&mut st).expect("avisa");
        assert!(aviso.contains('1'), "{aviso}");
        assert_eq!(st.asm.pilhas[0].tamanho, "M8");
        assert!(st.asm.pilhas[0].pecas.iter().all(|c| st.asm.name_of(*c).contains("M8")));
        assert_eq!(st.undo.len(), 1, "um desfazer");
        st.asm = st.undo.pop().unwrap();
        assert_eq!(st.asm.pilhas[0].tamanho, "M6");
        assert!(st.asm.pilhas[0].pecas.iter().all(|c| st.asm.name_of(*c).contains("M6")));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn trocar_o_tamanho_na_tabela_vale_para_os_equivalentes_com_um_desfazer() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let (mut st, d) = conjunto("tabela", &[[-15., 0.], [15., 0.]]);
        let id = st.asm.pilhas[0].id;
        let e = Estado { equivalentes: true, ..Default::default() };
        aplicar(&mut st, &e, Acao::Comprimento(id, 45.));
        assert_eq!(st.undo.len(), 1);
        assert!(st.asm.pilhas.iter().all(|p| p.comprimento == 45. && !p.atualizar_comprimento));
        // sem equivalentes, só a linha
        let e = Estado::default();
        aplicar(&mut st, &e, Acao::Tamanho(id, "M5".into()));
        assert_eq!(st.undo.len(), 2);
        let p = st.asm.pilhas.iter().find(|p| p.id == id).unwrap();
        assert_eq!(p.tamanho, "M5");
        assert!(!p.seguir_furo, "escolha à mão desliga o automático, senão o recálculo a desfaria");
        assert!(st.asm.pilhas.iter().any(|q| q.tamanho == "M6"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn equivalentes_tem_a_mesma_cor_e_os_outros_nao() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let (mut st, d) = conjunto("cor", &[[-15., 0.], [15., 0.], [0., 15.]]);
        let id = st.asm.pilhas[2].id;
        aplicar(&mut st, &Estado::default(), Acao::Comprimento(id, 45.));
        let v = egui::Visuals::dark();
        let c: Vec<Color32> = (0..3).map(|i| cor_do_grupo(&st.asm.pilhas, i, &v)).collect();
        assert_eq!(c[0], c[1]);
        assert_ne!(c[0], c[2]);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn apagar_na_tabela_tira_as_pecas_e_a_linha() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let (mut st, d) = conjunto("apagar", &[[0., 0.]]);
        let id = st.asm.pilhas[0].id;
        aplicar(&mut st, &Estado::default(), Acao::Apagar(id));
        assert!(st.asm.pilhas.is_empty());
        assert_eq!(st.asm.nodes.iter().filter(|n| matches!(n.kind, NodeKind::Part { .. })).count(), 2);
        let _ = std::fs::remove_dir_all(d);
    }

    /// Quantidade de cada arquivo de prendedor na lista de peças: `iso4762_M6x30` → 4.
    fn lista(st: &AsmState) -> std::collections::BTreeMap<String, u32> {
        let r = fenkra_montagem::bom::bom(&st.asm, st.dir().as_deref(), fenkra_montagem::bom::BomLevel::Topo);
        r.iter().filter(|x| x.path.to_string_lossy().contains("fixadores")).map(|x| (x.path.file_stem().unwrap().to_string_lossy().to_string(), x.qty)).collect()
    }

    fn conta(v: &[(&str, u32)]) -> std::collections::BTreeMap<String, u32> {
        v.iter().map(|(a, n)| (a.to_string(), *n)).collect()
    }

    /// Grava, abre de novo do disco e devolve a montagem reaberta com o assistente aberto.
    fn reabrir(st: &AsmState, d: &std::path::Path) -> AsmState {
        let arq = d.join("reaberta.fka");
        std::fs::write(&arq, st.asm.to_json()).unwrap();
        let mut novo = AsmState::new(Assembly::from_json(&std::fs::read_to_string(&arq).unwrap()).unwrap(), Some(arq));
        novo.solve();
        abrir(&mut novo, None);
        novo
    }

    /// O roteiro inteiro do assistente em quatro furos, com a lista de peças conferida a cada passo.
    #[test]
    fn roteiro_do_assistente_do_furo_a_lista_de_pecas() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let (mut st, d) = conjunto("roteiro", &[[-20., -20.], [20., -20.], [20., 20.], [-20., 20.]]);
        // 16 de chapa + 2 arruelas de 1,6 + porca de 5,2 + 2 passos de 1 = 26,4: L 30
        assert_eq!(lista(&st), conta(&[("iso4032_M6", 4), ("iso4762_M6x30", 4), ("iso7089_M6", 8)]));
        let inicio = st.asm.clone();
        abrir(&mut st, None);
        assert!(st.undo.is_empty() && st.asm == inicio, "abrir não muda nada");
        let ok = |st: &AsmState| st.asm.pilhas.iter().all(|p| st.pilhas_diag.de(p.id).is_some_and(|x| x.nivel == Nivel::Ok));
        assert!(ok(&st), "{:?}", st.pilhas_diag);
        let id = st.asm.pilhas[0].id;
        let e = Estado { equivalentes: true, ..Default::default() };

        aplicar(&mut st, &e, Acao::Familia(id, "iso4017".into()));
        assert_eq!(lista(&st), conta(&[("iso4017_M6x30", 4), ("iso4032_M6", 4), ("iso7089_M6", 8)]));
        // escolher o que já está não gasta desfazer
        aplicar(&mut st, &e, Acao::Familia(id, "iso4017".into()));
        assert_eq!(st.undo.len(), 1);
        aplicar(&mut st, &e, Acao::Tamanho(id, "M5".into()));
        // 16 + 2 × 1 + 4,7 + 2 × 0,8 = 24,3: L 25
        assert_eq!(lista(&st), conta(&[("iso4017_M5x25", 4), ("iso4032_M5", 4), ("iso7089_M5", 8)]));
        aplicar(&mut st, &e, Acao::Comprimento(id, 16.));
        for p in &st.asm.pilhas {
            let x = st.pilhas_diag.de(p.id).unwrap();
            assert!(x.nivel == Nivel::Erro && x.texto.contains("L16 não atravessa a pilha") && x.texto.contains("22.7 mm"), "{x:?}");
        }
        assert_eq!(lista(&st)["iso4017_M5x16"], 4, "o parafuso curto fica como a pessoa pediu, com o erro à vista");
        aplicar(&mut st, &e, Acao::Comprimento(id, 30.));
        assert!(st.asm.pilhas.iter().all(|p| st.pilhas_diag.de(p.id).unwrap().nivel != Nivel::Erro), "{:?}", st.pilhas_diag);
        aplicar(&mut st, &e, Acao::Arruela(id, false));
        assert_eq!(lista(&st), conta(&[("iso4017_M5x30", 4), ("iso4032_M5", 4)]));
        aplicar(&mut st, &Estado::default(), Acao::Porca(id, false));
        assert_eq!(lista(&st), conta(&[("iso4017_M5x30", 4), ("iso4032_M5", 3)]), "sem equivalentes, só a linha");

        let de_novo = reabrir(&st, &d);
        assert!(de_novo.undo.is_empty(), "reabrir não refaz nada");
        assert_eq!((de_novo.asm.pilhas.clone(), lista(&de_novo)), (st.asm.pilhas.clone(), lista(&st)));

        assert_eq!(st.undo.len(), 6, "um desfazer por mudança");
        while let Some(a) = st.undo.pop() {
            st.asm = a;
        }
        assert_eq!(st.asm, inicio);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn porca_do_ponto_manual_fica_do_outro_lado_das_pecas() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let (mut st, d) = conjunto("manual", &[[0., 0.]]);
        let a = st.asm.nodes.iter().find(|n| n.name == "A").unwrap().id;
        let mut e = Estado { novo: ("M6".into(), 20.), posicao: Some((a, [20., 20., 8.], [0., 0., -1.])), nova_porca: true, ..Default::default() };
        inserir(&mut st, &mut e).unwrap();
        assert_eq!(st.undo.len(), 1);
        let p = st.asm.pilhas.iter().find(|p| p.manual).unwrap().clone();
        let z = |st: &AsmState, i: usize| st.asm.node(p.pecas[i]).unwrap().placement.origin;
        assert!((z(&st, 0)[2] - 16.).abs() < 1e-6 && z(&st, 1)[2].abs() < 1e-6, "cabeça em {:?}, porca em {:?}", z(&st, 0), z(&st, 1));
        // 16 de chapa + 5,2 de porca: os 20 pedidos não chegam, e a linha diz
        let x = st.pilhas_diag.de(p.id).unwrap();
        assert!(x.nivel == Nivel::Erro && x.texto.contains("21.2"), "{x:?}");
        // arrastar a coordenada é um desfazer só, e a porca vai junto
        for (k, seg) in [(18., true), (12., true), (10., false)] {
            aplicar_junto(&mut st, &mut e, Acao::Mover(p.id, [k, 20., 8.]), seg);
        }
        assert_eq!(st.undo.len(), 2, "um arrasto, um desfazer");
        assert!((z(&st, 0)[0] - 10.).abs() < 1e-6 && (z(&st, 1)[0] - 10.).abs() < 1e-6 && z(&st, 1)[2].abs() < 1e-6);
        // tamanho que não existe: recusa sem deixar linha vazia nem desfazer
        let antes = st.asm.clone();
        (e.novo.0, e.posicao) = ("M999".into(), Some((a, [-20., 20., 8.], [0., 0., -1.])));
        assert!(inserir(&mut st, &mut e).is_err());
        assert_eq!((st.undo.len(), st.asm == antes), (2, true));
        let _ = std::fs::remove_dir_all(d);
    }

    /// Fileira pronta do painel curvo (27 rebites, 27 furos por chapa), com o assistente aberto nela.
    fn com_fileira(nome: &str) -> (AsmState, PathBuf, Id) {
        let d = std::env::temp_dir().join(format!("fenkra_assist_{nome}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mut st = AsmState::new(Assembly::new("t"), Some(d.join("f.fka")));
        crate::asm_fileira::demo(&mut st, "fileira_pronta");
        st.undo.clear();
        let id = st.asm.fileiras[0].id;
        abrir(&mut st, Some(id));
        (st, d, id)
    }

    fn furos(st: &mut AsmState, d: &std::path::Path) -> Vec<(usize, f64)> {
        st.refresh();
        ["demo_pele.fkp", "demo_reforco.fkp"].map(|n| fenkra_solidos::hole_table(&st.cache.get(&d.join(n), true).unwrap().doc)).iter().map(|t| (t.len(), t[0].diameter)).collect()
    }

    #[test]
    fn a_fileira_se_edita_no_assistente_com_um_desfazer_por_mudanca() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let (mut st, d, id) = com_fileira("fileira");
        assert!(st.undo.is_empty() && st.fixadores.as_ref().unwrap().sel == Some(id));
        let inicio = st.asm.clone();
        let e = Estado::default();
        let lugares = |st: &AsmState| st.asm.fileira(id).unwrap().pontos.iter().map(|p| (p.linha, p.pos, p.p, p.dir)).collect::<Vec<_>>();
        let postos = lugares(&st);
        assert_eq!(postos.len(), 27);
        let l = lista(&st);
        assert_eq!((l.len(), l.values().sum::<u32>()), (1, 27), "{l:?}");
        let (n0, f0) = furos(&mut st, &d)[0];
        assert_eq!(n0, 27);

        // família: parafuso com a pilha do assistente; mesmas posições, furos do tamanho novo
        aplicar(&mut st, &e, Acao::Familia(id, "iso4762".into()));
        assert_eq!(lugares(&st), postos);
        aplicar(&mut st, &e, Acao::Tamanho(id, "M5".into()));
        assert_eq!(lugares(&st), postos);
        // 3,6 de pega + 2 arruelas de 1 + porca de 4,7 + 2 passos de 0,8 = 11,9: L 12
        assert_eq!(lista(&st), conta(&[("iso4032_M5", 27), ("iso4762_M5x12", 27), ("iso7089_M5", 54)]));
        let f1 = furos(&mut st, &d);
        assert!(f1.iter().all(|x| *x == (27, 5.5)) && f0 != 5.5, "{f1:?}");

        // comprimento preso curto: erro à vista; de volta ao automático, some
        aplicar(&mut st, &e, Acao::Comprimento(id, 10.));
        let (s, _, t) = estado_da_fileira(st.asm.fileira(id).unwrap(), None);
        assert!(s == "✖" && t.contains("comprimento curto"), "{s} {t}");
        aplicar(&mut st, &e, Acao::Comprimento(id, 0.));
        assert_ne!(estado_da_fileira(st.asm.fileira(id).unwrap(), None).0, "✖");
        aplicar(&mut st, &e, Acao::Arruela(id, false));
        assert_eq!(lista(&st).get("iso7089_M5"), None);
        assert_eq!(lista(&st)["iso4032_M5"], 27);

        // um ponto só: outro tipo num, e outro pulado
        aplicar(&mut st, &e, Acao::Ponto(id, (0, 4), Some(Excecao::Trocar { familia: "an470".into(), tamanho: "AN470-5".into() })));
        aplicar(&mut st, &e, Acao::Ponto(id, (1, 2), Some(Excecao::Pular)));
        let l = lista(&st);
        assert_eq!((l["iso4032_M5"], l.iter().filter(|x| x.0.starts_with("an470")).map(|x| x.1).sum::<u32>()), (25, 1), "{l:?}");
        assert_eq!(st.undo.len(), 7);

        let de_novo = reabrir(&st, &d);
        assert!(de_novo.undo.is_empty());
        assert_eq!(lista(&de_novo), l);
        let (a, b) = (&de_novo.asm.fileiras[0].pontos, &st.asm.fileiras[0].pontos);
        assert!(a.len() == 26 && a.iter().zip(b).all(|(a, b)| (a.linha, a.pos, &a.tamanho, a.comprimento) == (b.linha, b.pos, &b.tamanho, b.comprimento) && (0..3).all(|k| (a.p[k] - b.p[k]).abs() < 1e-9)));

        // o recálculo das pilhas e o preencher furos não mexem no que é da fileira
        aplicar(&mut st, &e, Acao::Recalcular);
        assert_eq!(st.undo.len(), 7);
        while let Some(a) = st.undo.pop() {
            st.asm = a;
        }
        st.solve();
        assert_eq!(st.asm.fileiras[0].pontos, inicio.fileiras[0].pontos);
        assert_eq!(furos(&mut st, &d)[0], (27, f0));
        aplicar(&mut st, &e, Acao::Apagar(id));
        assert!(st.asm.fileiras.is_empty() && lista(&st).is_empty() && st.undo.len() == 1);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn com_a_caixa_da_fileira_aberta_a_mudanca_e_dela() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let (mut st, d, id) = com_fileira("caixa");
        crate::asm_fileira::abrir(&mut st, Some(id)).unwrap();
        assert!(st.fixadores.is_none(), "as duas caixas não ficam uma sobre a outra");
        let antes = st.asm.fileira(id).unwrap().pontos.clone();
        abrir(&mut st, Some(id));
        aplicar(&mut st, &Estado::default(), Acao::Familia(id, "hl18".into()));
        assert_eq!(st.asm.fileira(id).unwrap().familia, "hl18");
        assert_eq!(st.fileira.as_ref().unwrap().regra.familia, "hl18");
        assert!(st.undo.is_empty(), "o desfazer é o do Concluir da fileira");
        let e = st.fileira.take().unwrap();
        crate::asm_fileira::cancelar(&mut st, e);
        assert_eq!(st.asm.fileira(id).unwrap().pontos, antes);
        let _ = std::fs::remove_dir_all(d);
    }

    /// A tabela desenha pilhas e fileira juntas, sem pânico e sem largura maior que o painel.
    #[test]
    fn tabela_mostra_pilhas_e_fileiras() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let (st, d, id) = com_fileira("desenho");
        let ctx = egui::Context::default();
        let mut e = Estado { sel: Some(id), ..Default::default() };
        let mut largura = 0.;
        for _ in 0..3 {
            let mut saida = ctx.run_ui(Default::default(), |ui| {
                let r = ui.scope(|ui| {
                    let mut acao = None;
                    tabela(ui, &st, &mut e, &mut acao);
                    linha_aberta(ui, &st, &mut e, &mut acao);
                    assert!(acao.is_none());
                });
                largura = r.response.rect.width();
            });
            saida.textures_delta.clear();
        }
        assert!(largura > 300., "{largura}");
        let _ = std::fs::remove_dir_all(d);
    }
}
