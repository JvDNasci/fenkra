// SPDX-License-Identifier: LGPL-2.1-or-later
//! Instruções de montagem (B124, etapa 1): o painel dos passos e o nó delas na árvore.
//!
//! Escolher um passo mostra a montagem até ele no 3D: o que vem depois some da vista (sem mudar o que
//! está ligado na árvore) e as peças do passo se afastam pela explosão. Fechar o painel devolve a vista.
//! A página é gerada numa thread, a partir dos arquivos das peças, por isso a montagem precisa estar
//! salva.

use crate::app::App;
use crate::asm_ui::AsmState;
use crate::i18n::tr;
use eframe::egui::{self, Rect, RichText};
use fenkra_core::trabalho::Controle;
use fenkra_core::Id;
use fenkra_montagem::bom::BomRow;
use fenkra_montagem::display::{Cam, DisplayState, Explosao};
use fenkra_montagem::instrucoes::{AvisoInstrucao, Instrucoes, PassoInstrucao, PecaPasso};
use fenkra_pacote::instrucoes::{folhas_de_instrucoes, pagina_de_instrucoes, texto_do_aviso, Folhas, Rotulos};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

const PAINEL: &str = "instrucoes_montagem";

/// O que a thread devolve: a página web ou o PDF com um PNG por passo.
enum Gerado {
    Pagina(String),
    Folhas(Folhas),
}

struct Trabalho {
    rx: Receiver<Result<Gerado, String>>,
    controle: Controle,
    caminho: PathBuf,
}

#[derive(Default)]
struct Estado {
    aberto: bool,
    passo: usize,
    /// a vista 3D está mostrando um passo
    vendo: bool,
    /// mostrar o passo assim que houver malha
    mostrar: bool,
    /// enquadrar o passo quando a cena dele estiver pronta
    enquadrar: bool,
    /// a mudança de texto em curso já tem desfazer
    escrevendo: bool,
    trabalho: Option<Trabalho>,
    gravado: Option<PathBuf>,
    /// lista do passo escolhido; lê o PN no disco, então só se refaz quando o passo muda
    lista: Option<(usize, Vec<PecaPasso>, Vec<BomRow>)>,
}

thread_local! {
    static ST: RefCell<Estado> = RefCell::new(Estado::default());
}

/// Abre o painel (botão da barra).
pub fn abrir() {
    ST.with(|s| s.borrow_mut().aberto = true);
}

pub fn aberto() -> bool {
    ST.with(|s| s.borrow().aberto)
}

fn rotulos() -> Rotulos {
    let t = |s: &'static str| tr(s).to_string();
    Rotulos {
        idioma: if crate::i18n::english() { "en".into() } else { "pt-BR".into() },
        instrucoes: t("Instruções de montagem"),
        passo: t("Passo"),
        item: t("Item"),
        peca: t("Peça"),
        pn: t("PN"),
        quantidade: t("Qtd."),
        lista: t("Todas as peças"),
        conferir: t("Confira antes de usar"),
        fora: t("Peças que não estão em nenhum passo"),
        sumiu: t("peça que não está mais na montagem"),
        repetida: t("peça em mais de um passo"),
        sem_pecas: t("nenhuma peça neste passo"),
        sem_explosao: t("explosão que não existe mais"),
        sem_figura: t("Sem figura: nenhuma peça visível neste passo."),
    }
}

/// Leva o passo para a vista 3D. Devolve a câmera guardada nele.
fn mostrar(st: &mut AsmState, passo: usize) -> Option<Cam> {
    let c = crate::asm_exibicao::centros(st);
    st.live = st.asm.estado_do_passo(passo, &c);
    // o painel de exibição não refaz a explosão dele por cima
    st.exibicao.ao_vivo = false;
    st.dirty = true;
    st.live.camera
}

fn voltar_a_vista(st: &mut AsmState) {
    st.live = DisplayState::default();
    st.dirty = true;
}

/// O que o painel pediu neste quadro. Muda a montagem depois de desenhar, com um desfazer só.
enum Acao {
    Escolher(usize),
    Novo,
    DaExplosao(usize),
    Mover(usize, usize),
    Apagar(usize),
    PorSelecao,
    /// as peças que ficam no passo
    Pecas(Vec<PecaPasso>),
    TirarSumidas,
    GuardarVista,
    TirarVista,
    Explosao(Option<String>),
}

fn passo_ui(ui: &mut egui::Ui, st: &mut AsmState, e: &mut Estado, selecao: &[Id], acao: &mut Option<Acao>) {
    let i = e.passo;
    let mut p = st.asm.instrucoes.passos[i].clone();
    let mut mudou = ui.add(egui::TextEdit::singleline(&mut p.nome).hint_text(tr("Exemplo: Encaixe os pinos")).desired_width(f32::INFINITY)).on_hover_text(tr("Título do passo, como sai na página. Exemplo: Encaixe os pinos.")).changed();
    mudou |= ui.add(egui::TextEdit::multiline(&mut p.texto).hint_text(tr("Exemplo: Ponha um pino em cada canto e bata de leve até encostar.")).desired_rows(3).desired_width(f32::INFINITY)).on_hover_text(tr("O que a pessoa faz neste passo. Sai na página do jeito que você escreveu.")).changed();
    if mudou {
        let novo = p.clone();
        escrever(st, e, |x| x.passos[i] = novo);
    }
    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled(!selecao.is_empty(), egui::Button::new(tr("Pôr a seleção neste passo"))).on_hover_text(tr("As peças escolhidas na árvore ou na vista entram neste passo e saem do passo em que estavam.")).on_disabled_hover_text(tr("Escolha peças na árvore ou na vista primeiro.")).clicked() {
            *acao = Some(Acao::PorSelecao);
        }
        if ui.button(tr("Guardar a vista atual")).on_hover_text(tr("A página mostra este passo do ponto de vista em que a câmera está agora.")).clicked() {
            *acao = Some(Acao::GuardarVista);
        }
        if p.camera.is_some() && ui.button(tr("Vista automática")).on_hover_text(tr("Esquece a vista guardada: a página usa uma isométrica que enquadra o passo.")).clicked() {
            *acao = Some(Acao::TirarVista);
        }
    });
    ui.horizontal(|ui| {
        ui.label(tr("Explosão"));
        let atual = p.explosao.clone();
        egui::ComboBox::from_id_salt("instr_explosao").selected_text(atual.clone().unwrap_or_else(|| tr("nenhuma").to_string())).show_ui(ui, |ui| {
            if ui.selectable_label(atual.is_none(), tr("nenhuma")).clicked() {
                *acao = Some(Acao::Explosao(None));
            }
            for n in st.asm.explosoes.iter().map(|x| &x.nome) {
                if ui.selectable_label(atual.as_ref() == Some(n), n).clicked() {
                    *acao = Some(Acao::Explosao(Some(n.clone())));
                }
            }
        }).response.on_hover_text(tr("As peças do passo aparecem afastadas por esta explosão, com o caminho até o lugar. As explosões se criam no painel Exibição."));
    });
    if p.pecas.is_empty() {
        ui.label(RichText::new(tr("Nenhuma peça neste passo: escolha na árvore ou na vista e use Pôr a seleção neste passo.")).weak());
        return;
    }
    egui::CollapsingHeader::new(format!("{} ({})", tr("Peças do passo"), p.pecas.len())).id_salt("instr_pecas").default_open(false).show(ui, |ui| {
        let mut pecas = p.pecas.clone();
        let nome = |x: &PecaPasso| match st.asm.node(x.comp) {
            Some(n) => n.name.clone(),
            None => format!("⚠ {} ({})", x.nome, tr("não está mais na montagem")),
        };
        // B561: a caixa de seleção comum
        if !crate::campo_unico::so_tirar(ui, &format!("instr_pecas_{i}"), "Peças do passo", &mut pecas, &nome).is_empty() {
            *acao = Some(Acao::Pecas(pecas));
        }
    });
    if e.lista.as_ref().is_none_or(|(k, pecas, _)| *k != i || *pecas != p.pecas) {
        e.lista = Some((i, p.pecas.clone(), st.asm.lista_do_passo(st.dir().as_deref(), i)));
    }
    ui.label(RichText::new(tr("Lista do passo")).strong()).on_hover_text(tr("Calculada das peças do passo, com os números da lista de peças da montagem."));
    egui::Grid::new("instr_lista").striped(true).num_columns(4).show(ui, |ui| {
        for h in ["Item", "Peça", "PN", "Qtd."] {
            ui.label(RichText::new(tr(h)).strong());
        }
        ui.end_row();
        for r in e.lista.iter().flat_map(|l| &l.2) {
            ui.label(&r.item);
            ui.label(if r.config.is_empty() { r.name.clone() } else { format!("{} [{}]", r.name, r.config) });
            ui.label(&r.pn);
            ui.label(r.qty.to_string());
            ui.end_row();
        }
    });
    // B168: por onde as peças saem e se a ferramenta chega
    if let Some(novo) = crate::asm_sequencia_ui::secao(ui, st, i) {
        escrever(st, e, |x| x.passos[i].percurso = Some(novo));
    }
}

/// Muda um texto. O primeiro caractere guarda o desfazer; os seguintes entram no mesmo.
fn escrever(st: &mut AsmState, e: &mut Estado, f: impl FnOnce(&mut Instrucoes)) {
    if !std::mem::replace(&mut e.escrevendo, true) {
        st.push_undo();
    }
    f(&mut st.asm.instrucoes);
    st.modified = true;
}

fn aplicar(st: &mut AsmState, e: &mut Estado, a: Acao, selecao: &[Id], cam: Option<Cam>) {
    if let Acao::Escolher(i) = a {
        e.passo = i;
        return;
    }
    st.push_undo();
    st.modified = true;
    let i = e.passo;
    match a {
        Acao::Novo => {
            let n = st.asm.instrucoes.passos.len();
            st.asm.instrucoes.passos.push(PassoInstrucao { nome: format!("{} {}", tr("Passo"), n + 1), ..Default::default() });
            e.passo = n;
            st.asm.por_no_passo(n, selecao);
        }
        Acao::DaExplosao(k) => {
            let c = crate::asm_exibicao::centros(st);
            if let Some(x) = st.asm.explosoes.get(k).cloned() {
                st.asm.instrucoes.passos = st.asm.passos_da_explosao(&x, &c, tr("Peças de base"));
                e.passo = 0;
            }
        }
        Acao::PorSelecao => st.asm.por_no_passo(i, selecao),
        Acao::TirarSumidas => {
            let vivas: Vec<Id> = st.asm.nodes.iter().map(|n| n.id).collect();
            for p in &mut st.asm.instrucoes.passos {
                p.pecas.retain(|x| vivas.contains(&x.comp));
            }
        }
        outra => {
            let passos = &mut st.asm.instrucoes.passos;
            match outra {
                Acao::Mover(de, para) => {
                    let p = passos.remove(de);
                    passos.insert(para, p);
                    e.passo = para;
                }
                Acao::Apagar(k) => {
                    passos.remove(k);
                    e.passo = i.min(passos.len().saturating_sub(1));
                }
                Acao::Pecas(ficam) => passos[i].pecas = ficam,
                Acao::GuardarVista => passos[i].camera = cam,
                Acao::TirarVista => passos[i].camera = None,
                Acao::Explosao(n) => passos[i].explosao = n,
                _ => {}
            }
        }
    }
}

/// Estado vazio: ensina o caminho inteiro antes do primeiro clique.
fn primeiro_passo(ui: &mut egui::Ui) {
    ui.label(RichText::new(tr("Como começar")).strong());
    for (n, t) in ["Escolha na árvore ou na vista a peça que entra primeiro, como a base.", "Clique em + Passo: ela já entra nele.", "Repita na ordem em que se monta. No fim, exporte a página."].iter().enumerate() {
        ui.label(format!("{}. {}", n + 1, tr(t)));
    }
}

fn conteudo(ui: &mut egui::Ui, st: &mut AsmState, e: &mut Estado, selecao: &[Id], acao: &mut Option<Acao>) {
    let n = st.asm.instrucoes.passos.len();
    if n > 0 {
        ui.horizontal(|ui| {
            ui.label(tr("Título"));
            let mut t = st.asm.instrucoes.titulo.clone();
            if ui.add(egui::TextEdit::singleline(&mut t).hint_text(st.asm.name.clone())).on_hover_text(tr("Título da página. Vazio usa o nome da montagem. Exemplo: Montar a caixa.")).changed() {
                escrever(st, e, |x| x.titulo = t);
            }
        });
        let r = rotulos();
        let conferidos = st.asm.conferir_instrucoes();
        for a in &conferidos {
            ui.label(RichText::new(format!("⚠ {}", texto_do_aviso(&st.asm, a, &r))).small().color(crate::theme::st_warn()));
        }
        if conferidos.iter().any(|a| matches!(a, AvisoInstrucao::Sumiu { .. })) && ui.small_button(tr("Tirar as peças que sumiram")).on_hover_text(tr("Apaga dos passos as peças que não estão mais na montagem.")).clicked() {
            *acao = Some(Acao::TirarSumidas);
        }
        ui.separator();
    } else {
        primeiro_passo(ui);
    }
    for (i, p) in st.asm.instrucoes.passos.iter().enumerate() {
        ui.push_id(("instr", i), |ui| {
            ui.horizontal(|ui| {
                if ui.selectable_label(e.passo == i, format!("{} · {}  ({})", i + 1, p.nome, st.asm.pecas_vivas(i).len())).on_hover_text(tr("Mostra a montagem até este passo na vista 3D.")).clicked() {
                    *acao = Some(Acao::Escolher(i));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("✕").on_hover_text(tr("Apagar o passo; as peças ficam sem passo")).clicked() {
                        *acao = Some(Acao::Apagar(i));
                    }
                    if ui.add_enabled(i + 1 < n, egui::Button::new("⏷").small()).on_hover_text(tr("Fazer depois")).clicked() {
                        *acao = Some(Acao::Mover(i, i + 1));
                    }
                    if ui.add_enabled(i > 0, egui::Button::new("⏶").small()).on_hover_text(tr("Fazer antes")).clicked() {
                        *acao = Some(Acao::Mover(i, i - 1));
                    }
                });
            });
        });
    }
    ui.horizontal_wrapped(|ui| {
        if ui.button(tr("+ Passo")).on_hover_text(tr("Acrescenta um passo no fim, já com as peças escolhidas.")).clicked() {
            *acao = Some(Acao::Novo);
        }
        if n == 0 && !st.asm.explosoes.is_empty() {
            ui.menu_button(tr("Passos de uma explosão"), |ui| {
                for (k, x) in st.asm.explosoes.iter().enumerate() {
                    if ui.button(&x.nome).clicked() {
                        *acao = Some(Acao::DaExplosao(k));
                        ui.close();
                    }
                }
            }).response.on_hover_text(tr("Cria os passos na ordem inversa da explosão: o que sai por último entra primeiro."));
        }
    });
    if n == 0 {
        return;
    }
    ui.separator();
    passo_ui(ui, st, e, selecao, acao);
}

/// Painel das instruções.
pub fn painel(app: &mut App, ctx: &egui::Context, area: Rect) {
    use crate::paineis::{self, Encaixe};
    if !app.in_asm() || !aberto() {
        return;
    }
    let cam = app.camera_get();
    let posicao = app.settings.painel(PAINEL, Encaixe::Direita);
    let selecao = crate::asm_exibicao::selecao(app);
    let mut avisos: Vec<(String, bool)> = vec![];
    let mut cam_nova = None;
    let mut enquadra = false;
    let mut movido = None;
    ST.with(|s| {
        let mut guarda = s.borrow_mut();
        let e = &mut *guarda;
        let Some(st) = app.asm.as_mut() else { return };
        concluir(e, ctx, &mut avisos);
        // desfazer pode ter tirado o passo escolhido
        e.passo = e.passo.min(st.asm.instrucoes.passos.len().saturating_sub(1));
        if e.mostrar && st.view.is_some() {
            (e.mostrar, e.vendo) = (false, true);
            cam_nova = mostrar(st, e.passo);
            e.enquadrar = cam_nova.is_none();
        }
        if e.enquadrar && !st.dirty {
            e.enquadrar = false;
            enquadra = true;
        }
        let (mut acao, mut fechar, mut exportar) = (None, false, None);
        let saida = paineis::mostrar_bancada(ctx, area, PAINEL, tr("Instruções de montagem").to_string(), posicao, |ui, parte| match parte {
            paineis::Parte::Corpo => conteudo(ui, st, e, &selecao, &mut acao),
            paineis::Parte::Rodape => {
                // B601: a ação principal fica fixa embaixo
                ui.horizontal(|ui| {
                    exportar = saida_ui(ui, e, st.file.is_some());
                    fechar = ui.button(tr("✔ Concluir")).clicked();
                });
            }
        });
        if ctx.input(|i| i.pointer.any_pressed()) || !ctx.egui_wants_keyboard_input() {
            e.escrevendo = false;
        }
        movido = saida.movido;
        if let Some(a) = acao {
            let escolheu = matches!(a, Acao::Escolher(_));
            aplicar(st, e, a, &selecao, cam);
            e.vendo = !st.asm.instrucoes.passos.is_empty();
            if e.vendo {
                cam_nova = mostrar(st, e.passo);
                // só ao trocar de passo: mudar uma peça não mexe na vista de quem está trabalhando
                e.enquadrar = escolheu && cam_nova.is_none();
            } else {
                voltar_a_vista(st);
            }
        }
        if let Some(folhas) = exportar {
            comecar(st, e, folhas, ctx, &mut avisos);
        }
        if fechar || movido.as_ref().is_some_and(|m| m.fechado) {
            e.aberto = false;
            if std::mem::take(&mut e.vendo) {
                voltar_a_vista(st);
            }
        }
    });
    if let Some(m) = movido {
        app.settings.guardar_painel(PAINEL, paineis::Posicao { fechado: false, ..m });
    }
    if let Some(c) = cam_nova {
        app.camera_set(c);
    }
    if enquadra {
        app.fit_now();
    }
    for (t, erro) in avisos {
        app.toast(t, erro);
    }
}

/// Botões de saída. Devolve o pedido: `Some(false)` a página web, `Some(true)` o PDF e os PNG.
fn saida_ui(ui: &mut egui::Ui, e: &mut Estado, salva: bool) -> Option<bool> {
    if let Some(t) = &e.trabalho {
        let (feitos, total) = t.controle.progresso();
        ui.add(egui::ProgressBar::new(t.controle.fracao().unwrap_or(0.)).text(format!("{} {}/{total}", tr("Gerando a página"), feitos.min(total))));
        if ui.button(tr("Cancelar")).on_hover_text(tr("Para a geração e não grava nada.")).clicked() {
            t.controle.cancelar();
        }
        return None;
    }
    let mut pediu = None;
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled_ui(salva, |ui| crate::barra_comando::botao_principal(ui, tr("💾 Exportar página…").to_string(), 160.))
            .inner
            .on_hover_text(tr("Grava um arquivo .html só, com as figuras dentro. Abre em qualquer navegador, sem internet, e imprime em A4."))
            .on_disabled_hover_text(tr("Salve a montagem antes de exportar: as peças são lidas dos arquivos dela."))
            .clicked()
        {
            pediu = Some(false);
        }
        if ui
            .add_enabled(salva, egui::Button::new(tr("PDF e imagens…")))
            .on_hover_text(tr("Um PDF vetorial com uma folha A4 por passo e, ao lado dele, um PNG por passo. Exemplo: caixa.pdf e caixa_passo_01.png."))
            .on_disabled_hover_text(tr("Salve a montagem antes de exportar: as peças são lidas dos arquivos dela."))
            .clicked()
        {
            pediu = Some(true);
        }
        if let Some(p) = &e.gravado {
            if ui.button(tr("Abrir no navegador")).on_hover_text(p.display().to_string()).clicked() {
                let _ = crate::app::abrir_no_navegador(p);
            }
        }
    });
    pediu
}

fn comecar(st: &AsmState, e: &mut Estado, folhas: bool, ctx: &egui::Context, avisos: &mut Vec<(String, bool)>) {
    let Some(dir) = st.dir() else { return };
    let (tipo, ext) = if folhas { ("PDF", "pdf") } else { (tr("Página web"), "html") };
    let Some(caminho) = crate::dialogo_dono::novo().add_filter(tipo, &[ext]).set_file_name(format!("{} - {}.{ext}", st.asm.name, tr("instruções"))).save_file() else { return };
    let (asm, r, controle) = (st.asm.clone(), rotulos(), Controle::novo());
    let (tx, rx) = std::sync::mpsc::channel();
    let (acordar, c) = (ctx.clone(), controle.clone());
    let nasceu = std::thread::Builder::new().name("instrucoes".into()).spawn(move || {
        fenkra_kernel::reduzir_prioridade_da_thread();
        let _guarda = fenkra_kernel::ligar_cancelamento(c.bandeira());
        let _ = tx.send(if folhas { folhas_de_instrucoes(&asm, &dir, &r, Some(c)).map(Gerado::Folhas) } else { pagina_de_instrucoes(&asm, &dir, &r, Some(c)).map(Gerado::Pagina) });
        acordar.request_repaint();
    });
    match nasceu {
        Ok(_) => e.trabalho = Some(Trabalho { rx, controle, caminho: caminho.with_extension(ext) }),
        Err(x) => avisos.push((format!("{}: {x}", tr("Falha ao exportar")), true)),
    }
}

fn concluir(e: &mut Estado, ctx: &egui::Context, avisos: &mut Vec<(String, bool)>) {
    use std::sync::mpsc::TryRecvError;
    let Some(t) = &e.trabalho else { return };
    ctx.request_repaint_after(std::time::Duration::from_millis(250));
    let r = match t.rx.try_recv() {
        Err(TryRecvError::Empty) => return,
        // a thread morreu sem responder
        Err(TryRecvError::Disconnected) => Err(tr("a geração parou no meio").to_string()),
        Ok(r) => r,
    };
    let Some(t) = e.trabalho.take() else { return };
    avisos.push(match r {
        Err(_) if t.controle.cancelado() => (tr("Exportação cancelada: nada foi gravado.").to_string(), false),
        Err(x) => (format!("{}: {x}", tr("Falha ao exportar")), true),
        Ok(g) => match gravar_saida(&t.caminho, g) {
            Err(x) => (format!("{}: {x}", t.caminho.display()), true),
            Ok(()) => {
                let m = format!("{}: {}", tr("Exportado"), t.caminho.display());
                e.gravado = Some(t.caminho);
                (m, false)
            }
        },
    });
}

/// Grava a página, ou o PDF com os PNG ao lado (`<nome>_passo_01.png`…).
fn gravar_saida(caminho: &std::path::Path, g: Gerado) -> std::io::Result<()> {
    match g {
        Gerado::Pagina(h) => std::fs::write(caminho, h),
        Gerado::Folhas(f) => {
            std::fs::write(caminho, f.pdf)?;
            let nome = caminho.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            f.pngs.iter().enumerate().try_for_each(|(i, p)| std::fs::write(caminho.with_file_name(format!("{nome}_passo_{:02}.png", i + 1)), p))
        }
    }
}

/// Nó "Instruções" na árvore da montagem: um passo por linha; clicar abre o painel nele.
pub fn na_arvore(ui: &mut egui::Ui, st: &AsmState) {
    let i = &st.asm.instrucoes;
    let errado = !st.asm.conferir_instrucoes().is_empty();
    let titulo = RichText::new(format!("{} ({}){}", tr("Instruções"), i.passos.len(), if errado { " ⚠" } else { "" }));
    let titulo = if errado { titulo.color(crate::theme::st_warn()) } else { titulo };
    let _ = crate::tree_ui::grupo(ui, "arvore_instrucoes", Some("asm_instrucoes"), titulo, false).corpo(ui, |ui| {
        let ir = |ui: &mut egui::Ui, t: String, k: usize| {
            crate::tree_ui::marca(ui);
            if ui.selectable_label(false, RichText::new(t).small()).on_hover_text(tr("Abre as instruções de montagem neste passo.")).clicked() {
                ST.with(|s| {
                    let mut e = s.borrow_mut();
                    (e.aberto, e.passo, e.mostrar) = (true, k, !i.passos.is_empty());
                });
            }
        };
        if i.passos.is_empty() {
            ir(ui, tr("Criar passos…").to_string(), 0);
        }
        for (k, p) in i.passos.iter().enumerate() {
            ir(ui, format!("{} · {}  ({})", k + 1, p.nome, st.asm.pecas_vivas(k).len()), k);
        }
    });
}

/// Mídia de ajuda: a parte inteira de `q` é o passo e a fração leva as peças dele até o lugar.
pub fn midia(st: &mut AsmState, q: f64) {
    let n = st.asm.instrucoes.passos.len();
    let passo = (q as usize).min(n.saturating_sub(1));
    let falta = (1. - (q - passo as f64) * 1.4).clamp(0., 1.);
    ST.with(|s| {
        let mut e = s.borrow_mut();
        (e.passo, e.mostrar) = (passo, false);
    });
    mostrar(st, passo);
    for (_, d) in &mut st.live.offsets {
        *d = d.map(|x| x * falta);
    }
    if falta == 0. {
        st.live.linhas.clear();
    }
}

/// `FENKRA_DEMO_ASM=instrucoes|instrucoes_aviso|instrucoes_vazio`: caixa com quatro pinos e tampa em
/// três passos, no segundo; `_aviso` tira a tampa e acrescenta uma peça sem passo; `_vazio` começa sem
/// passos.
pub fn demo(st: &mut AsmState, nome: &str) {
    use fenkra_core::{BoolOp, Document, Extent, Extrude, FeatureKind, OriginPlane, PlaneRef, Sketch, SketchData};
    use fenkra_montagem::{Assembly, NodeKind, Placement};
    let Some(dir) = st.dir() else { return };
    for (arquivo, pn, tam, alto) in [("base", "CX-01", [100., 60.], "10"), ("pino", "CX-02", [6., 6.], "30"), ("tampa", "CX-03", [100., 60.], "8")] {
        let mut d = Document::new(arquivo);
        d.props.pn = pn.into();
        let mut data = SketchData::default();
        {
            let mut al = || d.alloc();
            data.add_rect(&mut al, [0., 0.], tam, false);
        }
        let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
        d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind(alto.into()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
        let _ = std::fs::write(dir.join(format!("{arquivo}.fkp")), d.to_json());
    }
    let mut a = Assembly::new("Caixa");
    let peca = |p: &str| NodeKind::Part { path: format!("{p}.fkp") };
    let em = |x, y, z| Placement { origin: [x, y, z], ..Default::default() };
    let base = a.add_component("Base", peca("base"), em(0., 0., 0.), None);
    let pinos: Vec<Id> = [(4., 4.), (90., 4.), (4., 50.), (90., 50.)].iter().enumerate().map(|(k, (x, y))| a.add_component(&format!("Pino {}", k + 1), peca("pino"), em(*x, *y, 10.), None)).collect();
    let tampa = a.add_component("Tampa", peca("tampa"), em(0., 0., 40.), None);
    let mut x = Explosao::nova("Abrir a caixa");
    x.passo_da_seta(vec![tampa], [0., 0., 60.]);
    x.passo_da_seta(pinos.clone(), [0., 0., 40.]);
    a.explosoes = vec![x];
    if nome != "instrucoes_vazio" {
        let passo = |nome: &str, texto: &str, explode: bool| PassoInstrucao { nome: nome.into(), texto: texto.into(), explosao: explode.then(|| "Abrir a caixa".to_string()), ..Default::default() };
        a.instrucoes.passos = vec![passo("Apoie a base", "Ponha a base na bancada, com a face lisa para baixo.", false), passo("Coloque os pinos", "Ponha um pino em cada canto.", true), passo("Feche com a tampa", "Alinhe a tampa com os pinos e empurre até encostar.", true)];
        a.por_no_passo(0, &[base]);
        a.por_no_passo(1, &pinos);
        a.por_no_passo(2, &[tampa]);
    }
    if nome == "instrucoes_aviso" {
        a.delete(tampa);
        a.add_component("Alça", peca("pino"), em(47., 27., 48.), None);
    }
    let vazio = a.instrucoes.passos.is_empty();
    st.asm = a;
    st.dirty = true;
    ST.with(|s| {
        let mut e = s.borrow_mut();
        (e.aberto, e.passo, e.mostrar) = (true, 1, !vazio);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use fenkra_montagem::{Assembly, NodeKind, Placement};

    fn estado() -> (AsmState, Id, Id) {
        let mut a = Assembly::new("par");
        let b = a.add_component("base", NodeKind::Part { path: "a.fkp".into() }, Placement::default(), None);
        let t = a.add_component("tampa", NodeKind::Part { path: "b.fkp".into() }, Placement { origin: [0., 0., 10.], ..Default::default() }, None);
        (AsmState::new(a, None), b, t)
    }

    #[test]
    fn passo_novo_leva_a_selecao_e_cada_acao_tem_um_desfazer() {
        let (mut st, b, t) = estado();
        let mut e = Estado::default();
        aplicar(&mut st, &mut e, Acao::Novo, &[b], None);
        aplicar(&mut st, &mut e, Acao::Novo, &[t], None);
        assert_eq!((e.passo, st.undo.len()), (1, 2));
        assert_eq!((st.asm.pecas_vivas(0), st.asm.pecas_vivas(1)), (vec![b], vec![t]));
        aplicar(&mut st, &mut e, Acao::Mover(1, 0), &[], None);
        assert_eq!((e.passo, st.asm.pecas_vivas(0)), (0, vec![t]));
        aplicar(&mut st, &mut e, Acao::Apagar(0), &[], None);
        aplicar(&mut st, &mut e, Acao::Apagar(0), &[], None);
        assert!(st.asm.instrucoes.passos.is_empty() && e.passo == 0);
    }

    #[test]
    fn ver_o_passo_esconde_o_que_vem_depois_sem_mexer_na_arvore() {
        let (mut st, b, t) = estado();
        let mut e = Estado::default();
        aplicar(&mut st, &mut e, Acao::Novo, &[b], None);
        aplicar(&mut st, &mut e, Acao::Novo, &[t], None);
        mostrar(&mut st, 0);
        assert_eq!(st.live.hidden, vec![t]);
        assert!(st.asm.nodes.iter().all(|n| n.visible), "a visibilidade salva não muda");
        voltar_a_vista(&mut st);
        assert!(st.live.hidden.is_empty());
    }

    #[test]
    fn escrever_guarda_um_desfazer_por_texto() {
        let (mut st, ..) = estado();
        let mut e = Estado::default();
        for t in ["M", "Mo", "Mon"] {
            escrever(&mut st, &mut e, |x| x.titulo = t.into());
        }
        assert_eq!((st.undo.len(), st.asm.instrucoes.titulo.as_str()), (1, "Mon"));
    }
}
