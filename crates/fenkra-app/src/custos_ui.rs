// SPDX-License-Identifier: LGPL-2.1-or-later
//! Custos (B118): painel com a conta aberta da peça ou da montagem, e a coluna de custo da lista de
//! peças.
//!
//! O levantamento das quantidades recalcula peças, então roda numa fila própria, com cancelar. Ele se
//! refaz sozinho quando a peça ou a montagem muda. Aplicar os preços é imediato: mexer num preço
//! atualiza o total na hora.
//!
//! Os preços ficam em `%APPDATA%\Fenkra\custos\modelo.json`, nunca no arquivo da peça: preço é
//! informação da empresa e não pode viajar junto quando alguém manda o projeto.

use crate::app::{loc, App};
use crate::i18n::tr;
use crate::ui_ext::dv;
use eframe::egui::{self, Rect, RichText};
use fenkra_core::trabalho::{Controle, Fila};
use fenkra_core::Document;
use fenkra_custos::{Aviso, Base, CustoItem, Grandeza, Linha, ModeloCusto, Origem, Pendencia, PrecoCompra, PrecoMaterial, Processo, Quem, Taxa, Valor};
use fenkra_montagem::bom::{bom, BomLevel, BomRow};
use fenkra_montagem::custo::{custear_montagem, levantar, quantidades, CustoLinha, CustoMontagem, PecaLevantada};
use fenkra_montagem::Assembly;
use std::cell::RefCell;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

enum Pedido {
    Peca(Box<Document>),
    Montagem(Box<Assembly>, Option<PathBuf>),
}

/// Pedido com a assinatura do que ele mede.
type Trabalho = (u64, Pedido);
type Medido = (u64, Vec<PecaLevantada>);

struct Estado {
    aberto: bool,
    /// a lista de peças mostra as colunas de custo
    na_lista: bool,
    modelo: ModeloCusto,
    carregado: bool,
    /// há mudança no modelo que não foi gravada
    por_gravar: bool,
    erro: Option<String>,
    lote: u32,
    fila: Option<Fila<Trabalho, Medido>>,
    /// pedido em andamento
    andando: Option<(u64, Controle)>,
    /// a pessoa cancelou o levantamento desta assinatura: não recomeça sozinho
    cancelado: Option<u64>,
    medido: Option<Medido>,
    /// assinatura do que está aberto, relida a cada segundo na montagem (ela consulta o disco)
    assinatura: u64,
    lida_em: f64,
    /// peça escolhida na montagem
    escolhida: Option<String>,
    /// custo por linha da lista de peças, refeito só quando algo muda
    linhas: Option<(u64, Vec<CustoLinha>)>,
    demo_lido: bool,
}

impl Default for Estado {
    fn default() -> Self {
        Estado {
            aberto: false,
            na_lista: false,
            modelo: ModeloCusto::de_exemplo(),
            carregado: false,
            por_gravar: false,
            erro: None,
            lote: 1,
            fila: None,
            andando: None,
            cancelado: None,
            medido: None,
            assinatura: 0,
            lida_em: f64::NEG_INFINITY,
            escolhida: None,
            linhas: None,
            demo_lido: false,
        }
    }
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

/// Onde fica o modelo de custo da pessoa.
pub fn caminho_do_modelo() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Fenkra").join("custos").join("modelo.json"))
}

fn resumo(h: impl Hash) -> u64 {
    let mut s = std::hash::DefaultHasher::new();
    h.hash(&mut s);
    s.finish()
}

fn assinatura_da_peca(app: &App) -> u64 {
    let d = &app.open.doc;
    resumo((0u8, app.geracao(), &d.name, format!("{:?}", d.props), &d.tabela.ativa))
}

/// A lista de peças e a data de cada arquivo: peça salva de novo refaz o levantamento.
fn assinatura_da_montagem(a: &Assembly, dir: Option<&Path>) -> u64 {
    let l: Vec<_> = bom(a, dir, BomLevel::Pecas).into_iter().map(|r| (std::fs::metadata(&r.path).and_then(|m| m.modified()).ok(), r.key, r.qty, r.config)).collect();
    // subconjunto que some ou volta muda a lista sem mudar as peças
    let s: Vec<_> = bom(a, dir, BomLevel::Topo).into_iter().filter(|r| r.sub).map(|r| (r.path.exists(), r.key)).collect();
    resumo((1u8, l, s))
}

fn medir(t: Trabalho, ctl: &Controle) -> Option<Medido> {
    let _guarda = fenkra_kernel::ligar_cancelamento(ctl.bandeira());
    let pecas = match t.1 {
        Pedido::Peca(d) => vec![PecaLevantada { key: String::new(), nome: d.name.clone(), config: d.tabela.ativa.clone(), qtd: 1, quantidades: quantidades(&d) }],
        Pedido::Montagem(a, dir) => levantar(&a, dir.as_deref(), Some(ctl))?,
    };
    Some((t.0, pecas))
}

impl Estado {
    fn carregar(&mut self) {
        if std::mem::replace(&mut self.carregado, true) {
            return;
        }
        if let Some(p) = caminho_do_modelo().filter(|p| p.exists()) {
            match ModeloCusto::abrir(&p) {
                Ok(m) => self.modelo = m,
                Err(e) => self.erro = Some(e),
            }
        }
    }

    /// Recebe o que ficou pronto e pede o levantamento quando o que está aberto mudou.
    fn acompanhar(&mut self, ctx: &egui::Context, pedido: impl FnOnce() -> Pedido) {
        self.carregar();
        if let Some(m) = self.fila.as_ref().and_then(Fila::receber) {
            if self.andando.as_ref().is_some_and(|(s, _)| *s == m.0) {
                self.andando = None;
            }
            self.medido = Some(m);
            self.linhas = None;
        }
        let s = self.assinatura;
        let em_dia = self.medido.as_ref().is_some_and(|m| m.0 == s) || self.andando.as_ref().is_some_and(|a| a.0 == s) || self.cancelado == Some(s);
        if !em_dia {
            self.cancelado = None;
            let c = ctx.clone();
            let fila = self.fila.get_or_insert_with(|| Fila::nova("custos", |_, novo| novo, || Box::new(medir), move || c.request_repaint()));
            self.andando = Some((s, fila.enviar((s, pedido()))));
        }
        if self.andando.is_some() {
            // o progresso anda sem a pessoa mexer o mouse
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
    }

    fn acompanhar_montagem(&mut self, ctx: &egui::Context, a: &Assembly, dir: Option<&Path>) {
        let agora = ctx.input(|i| i.time);
        if agora - self.lida_em > 1. {
            self.lida_em = agora;
            self.assinatura = assinatura_da_montagem(a, dir);
        }
        self.acompanhar(ctx, || Pedido::Montagem(Box::new(a.clone()), dir.map(Path::to_path_buf)));
    }

    /// Custo do que está aberto, se o levantamento é dele.
    fn custo(&self) -> Option<CustoMontagem> {
        self.medido.as_ref().filter(|m| m.0 == self.assinatura).map(|m| custear_montagem(&m.1, self.lote, &self.modelo))
    }

    fn mudou_o_modelo(&mut self) {
        self.por_gravar = true;
        self.linhas = None;
    }
}

fn sep() -> char {
    if crate::i18n::english() { '.' } else { ',' }
}

/// Dinheiro com o símbolo da moeda e o milhar separado.
fn dinheiro(m: &ModeloCusto, v: Valor) -> String {
    let t = v.texto(sep());
    let (int, dec) = t.split_once(sep()).unwrap_or((&t, "00"));
    let (sinal, int) = int.strip_prefix('-').map_or(("", int), |r| ("-", r));
    let mut g = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            g.push(if sep() == ',' { '.' } else { ',' });
        }
        g.push(c);
    }
    format!("{} {sinal}{g}{}{dec}", m.moeda.simbolo, sep())
}

fn num(v: f64) -> String {
    let t = format!("{v:.4}");
    loc(t.trim_end_matches('0').trim_end_matches('.').to_string())
}

fn nome_da_linha(l: &Linha) -> String {
    match &l.origem {
        Origem::Material { material, perfil, .. } if perfil.is_empty() => material.clone(),
        Origem::Material { material, perfil, .. } => format!("{perfil} · {material}"),
        Origem::Processo { nome, quem, .. } => format!("{nome} · {}", tr(if *quem == Quem::Maquina { "máquina" } else { "pessoa" })),
        Origem::Compra(c) => c.item.clone(),
    }
}

/// De onde saiu a quantidade: a conta que a pessoa refaz na calculadora.
fn conta_da_linha(l: &Linha, pecas: u32) -> String {
    match &l.origem {
        Origem::Material { liquido, perda_pct, .. } => format!("{} {} {} × {pecas} + {}% {}", num(*liquido), l.unidade, tr("por peça"), num(*perda_pct), tr("de perda")),
        Origem::Processo { por, preparo_min, por_peca, min_por_unidade, .. } => {
            format!("({} min {} + {} {} × {pecas} × {} min) ÷ 60", num(*preparo_min), tr("de preparo"), num(*por_peca), tr(por.rotulo()), num(*min_por_unidade))
        }
        Origem::Compra(_) => format!("{pecas} {}", tr("comprada(s) pronta(s)")),
    }
}

/// O que falta, em uma frase, com o que fazer.
fn texto_da_pendencia(p: &Pendencia) -> String {
    match p {
        Pendencia::SemMaterial => tr("A peça não tem material: escolha um nas propriedades dela.").into(),
        Pendencia::SemPreco { material, perfil } if perfil.is_empty() => format!("{}: {material}", tr("Sem preço para o material")),
        Pendencia::SemPreco { material, perfil } => format!("{}: {perfil} · {material}", tr("Sem preço para o material")),
        Pendencia::SemMedida { material, base } => format!("{material}: {} {}", tr("o preço é por"), format_args!("{} {}", base.unidade(), tr("e a peça não tem essa medida"))),
        Pendencia::SemProcesso(g) => format!("{}: {}", tr("Nenhum processo cadastrado por"), tr(g.rotulo())),
        Pendencia::ProcessoSemTaxa(n) => format!("{n}: {}", tr("falta o tempo ou o valor da hora")),
        Pendencia::SemPrecoDeCompra(n) => format!("{}: {n}", tr("Sem preço de compra")),
        Pendencia::SemQuantidade(m) if m.is_empty() => tr("A peça não tem forma para medir.").into(),
        Pendencia::SemQuantidade(m) => format!("{}: {m}", tr("O modelo 3D não deu a quantidade")),
        Pendencia::ForaDoLimite => tr("Quantidade ou preço fora do limite da conta.").into(),
    }
}

/// Acrescenta ao modelo a linha que falta, com preço em branco. `false` quando não é caso de linha nova.
fn acrescentar(m: &mut ModeloCusto, p: &Pendencia) -> bool {
    match p {
        Pendencia::SemPreco { material, perfil } if m.material(material, perfil).is_none() => {
            // barra se compra por metro; o resto, por quilo
            let por = if perfil.is_empty() { Base::Kg } else { Base::M };
            m.materiais.push(PrecoMaterial { material: material.clone(), perfil: perfil.clone(), por, ..Default::default() });
        }
        Pendencia::SemProcesso(g) => {
            let nome = tr(match g {
                Grandeza::CorteM => "Corte da chapa",
                Grandeza::Perfuracao => "Entrada de corte",
                Grandeza::Dobra => "Dobra",
                Grandeza::Furo => "Furação",
                Grandeza::SoldaM => "Solda",
                Grandeza::Barra => "Corte de barra",
                Grandeza::Peca => "Acabamento",
            });
            m.processos.push(Processo { nome: nome.into(), por: *g, preparo_min: 0., min_por_unidade: 1., hora_maquina: Taxa(0), hora_homem: Taxa(0), ativo: true, exemplo: false });
        }
        Pendencia::SemPrecoDeCompra(n) if m.compra(std::slice::from_ref(n)).is_none() => m.comprados.push(PrecoCompra { item: n.clone(), ..Default::default() }),
        _ => return false,
    }
    true
}

/// Campo de preço. Editar o número confirma: ele deixa de ser o de fábrica.
fn campo_taxa(ui: &mut egui::Ui, t: &mut Taxa, exemplo: &mut bool, rotulo: &str, simbolo: &str, dica: &str) -> bool {
    let mut v = t.0 as f64 / 1e4;
    if !ui.add(dv(&mut v).speed(0.5).range(0.0..=1e8).max_decimals(4).min_decimals(2).rotulo(rotulo).prefix(format!("{simbolo} ")).dica(dica)).changed() {
        return false;
    }
    *t = Taxa((v * 1e4).round() as i64);
    *exemplo = false;
    true
}

/// Marca de preço de fábrica: um clique confirma o valor como está.
fn marca_exemplo(ui: &mut egui::Ui, exemplo: &mut bool) -> bool {
    if !*exemplo {
        return false;
    }
    let r = ui.small_button(RichText::new(tr("exemplo")).color(crate::theme::st_warn())).on_hover_text(tr("Número de fábrica, só para a conta andar. Troque pelo seu, ou clique aqui para confirmar este."));
    *exemplo = !r.clicked();
    r.clicked()
}

#[derive(PartialEq)]
enum Acao {
    Gravar,
    Abrir,
    Exportar,
    Exemplo,
    Csv,
}

/// Edição do modelo de custo. Devolve se algo mudou.
fn editar_modelo(ui: &mut egui::Ui, m: &mut ModeloCusto, acao: &mut Option<Acao>) -> bool {
    let mut mudou = false;
    let simbolo = m.moeda.simbolo.clone();
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Nome"));
        mudou |= ui.add(egui::TextEdit::singleline(&mut m.nome).desired_width(130.)).on_hover_text(tr("Nome do modelo de custo, citado no CSV junto com a revisão.")).changed();
        ui.label(tr("Moeda"));
        mudou |= ui.add(egui::TextEdit::singleline(&mut m.moeda.simbolo).desired_width(40.)).on_hover_text(tr("Símbolo que aparece antes dos valores. Trocar não converte os preços.")).changed();
        ui.label(RichText::new(format!("rev. {}", m.revisao)).small().weak()).on_hover_text(tr("Sobe a cada gravação que muda algo. A revisão anterior fica guardada ao lado do arquivo."));
    });
    ui.horizontal_wrapped(|ui| {
        let a = ui.add(dv(&mut m.perda_pct).speed(0.5).range(0.0..=1000.).rotulo(tr("Perda")).suffix(" %").dica(tr("Sobra e retalho, sobre a quantidade líquida de material. Um material pode ter a perda dele. Exemplo: 10% em 2 kg cobra 2,2 kg."))).changed();
        let b = ui.add(dv(&mut m.margem_pct).speed(0.5).range(0.0..=10000.).rotulo(tr("Margem sobre o custo")).suffix(" %").dica(tr("Preço = custo + esta porcentagem do custo. Exemplo: 20% sobre 100,00 dá 120,00."))).changed();
        if a || b {
            m.percentuais_exemplo = false;
        }
        mudou |= a | b | marca_exemplo(ui, &mut m.percentuais_exemplo);
    });
    let mut tirar = None;
    crate::editor::section(ui, "Materiais");
    for (i, x) in m.materiais.iter_mut().enumerate() {
        ui.push_id(("custo_mat", i), |ui| {
            ui.horizontal_wrapped(|ui| {
                mudou |= ui.add(egui::TextEdit::singleline(&mut x.material).desired_width(150.).hint_text(tr("material"))).on_hover_text(tr("Nome do material, igual ao das propriedades da peça. Exemplo: Aço 1020.")).changed();
                mudou |= ui.add(egui::TextEdit::singleline(&mut x.perfil).desired_width(70.).hint_text(tr("perfil"))).on_hover_text(tr("Vale só para este perfil da lista de corte. Vazio vale para qualquer forma. Exemplo: 40x3.")).changed();
                mudou |= campo_taxa(ui, &mut x.preco, &mut x.exemplo, "", &simbolo, tr("Preço de compra por unidade. Zero conta como preço não informado: a peça fica pendente."));
                let antes = x.por;
                egui::ComboBox::from_id_salt("por").width(44.).selected_text(format!("/ {}", x.por.unidade())).show_ui(ui, |ui| {
                    for b in Base::TODAS {
                        ui.selectable_value(&mut x.por, b, format!("/ {}", b.unidade()));
                    }
                }).response.on_hover_text(tr("Unidade em que o material é comprado: massa, área da chapa ou comprimento da barra."));
                mudou |= x.por != antes;
                let mut propria = x.perda_pct.is_some();
                if ui.checkbox(&mut propria, tr("perda própria")).on_hover_text(tr("Ligado: este material usa a perda ao lado no lugar da perda do modelo.")).changed() {
                    x.perda_pct = propria.then_some(10.);
                    mudou = true;
                }
                if let Some(p) = x.perda_pct.as_mut() {
                    mudou |= ui.add(dv(p).speed(0.5).range(0.0..=1000.).suffix(" %").dica(tr("Perda deste material."))).changed();
                }
                mudou |= marca_exemplo(ui, &mut x.exemplo);
                if ui.small_button("✕").on_hover_text(tr("Tirar esta linha")).clicked() {
                    tirar = Some((0, i));
                }
            });
        });
    }
    if ui.small_button(tr("+ Material")).on_hover_text(tr("Acrescenta um preço de material.")).clicked() {
        m.materiais.push(PrecoMaterial::default());
        mudou = true;
    }
    crate::editor::section(ui, "Processos");
    for (i, x) in m.processos.iter_mut().enumerate() {
        ui.push_id(("custo_proc", i), |ui| {
            ui.horizontal_wrapped(|ui| {
                mudou |= ui.checkbox(&mut x.ativo, "").on_hover_text(tr("Desligado, o processo sai da conta e o painel avisa.")).changed();
                mudou |= ui.add(egui::TextEdit::singleline(&mut x.nome).desired_width(120.)).on_hover_text(tr("Nome do processo, como aparece na conta.")).changed();
                let antes = x.por;
                egui::ComboBox::from_id_salt("grandeza").selected_text(format!("{} {}", tr("por"), tr(x.por.rotulo()))).show_ui(ui, |ui| {
                    for g in Grandeza::TODAS {
                        ui.selectable_value(&mut x.por, g, format!("{} {}", tr("por"), tr(g.rotulo())));
                    }
                }).response.on_hover_text(tr("O que o programa conta no modelo 3D para este processo."));
                mudou |= x.por != antes;
                mudou |= marca_exemplo(ui, &mut x.exemplo);
                if ui.small_button("✕").on_hover_text(tr("Tirar esta linha")).clicked() {
                    tirar = Some((1, i));
                }
            });
            ui.indent("tempos", |ui| {
                ui.horizontal_wrapped(|ui| {
                    let a = ui.add(dv(&mut x.preparo_min).speed(0.5).range(0.0..=1e5).rotulo(tr("Preparo")).suffix(" min").dica(tr("Tempo de preparar a máquina, uma vez por lote. Exemplo: 10 min para um lote de 20 peças dá meio minuto em cada."))).changed();
                    let b = ui.add(dv(&mut x.min_por_unidade).speed(0.1).range(0.0..=1e5).rotulo(tr("Tempo")).suffix(" min").dica(tr("Minutos por unidade contada no modelo 3D. Exemplo: 0,5 min por dobra."))).changed();
                    x.exemplo &= !(a || b);
                    mudou |= a | b;
                    mudou |= campo_taxa(ui, &mut x.hora_maquina, &mut x.exemplo, tr("Hora da máquina"), &simbolo, tr("Valor de uma hora da máquina. Zero: não entra na conta."));
                    mudou |= campo_taxa(ui, &mut x.hora_homem, &mut x.exemplo, tr("Hora da pessoa"), &simbolo, tr("Valor de uma hora de quem opera. Zero: não entra na conta."));
                });
            });
        });
    }
    if ui.small_button(tr("+ Processo")).on_hover_text(tr("Acrescenta um processo, com tempo e valor da hora.")).clicked() {
        m.processos.push(Processo { nome: tr("Processo").into(), por: Grandeza::Peca, preparo_min: 0., min_por_unidade: 0., hora_maquina: Taxa(0), hora_homem: Taxa(0), ativo: true, exemplo: false });
        mudou = true;
    }
    crate::editor::section(ui, "Comprados prontos");
    ui.label(RichText::new(tr("Parafusos, rolamentos e serviços de fora, pelo PN ou pelo nome. Um preço aqui vale no lugar da conta de fabricação.")).small().weak());
    for (i, x) in m.comprados.iter_mut().enumerate() {
        ui.push_id(("custo_compra", i), |ui| {
            ui.horizontal_wrapped(|ui| {
                mudou |= ui.add(egui::TextEdit::singleline(&mut x.item).desired_width(180.).hint_text(tr("PN ou nome"))).on_hover_text(tr("PN da peça, ou o nome dela na montagem. Exemplo: PF-08.")).changed();
                mudou |= campo_taxa(ui, &mut x.preco, &mut x.exemplo, "", &simbolo, tr("Preço de uma unidade. Zero conta como preço não informado: a peça fica pendente."));
                mudou |= marca_exemplo(ui, &mut x.exemplo);
                if ui.small_button("✕").on_hover_text(tr("Tirar esta linha")).clicked() {
                    tirar = Some((2, i));
                }
            });
        });
    }
    if ui.small_button(tr("+ Comprado")).on_hover_text(tr("Acrescenta um item comprado pronto.")).clicked() {
        m.comprados.push(PrecoCompra::default());
        mudou = true;
    }
    if let Some((lista, i)) = tirar {
        match lista {
            0 => drop(m.materiais.remove(i)),
            1 => drop(m.processos.remove(i)),
            _ => drop(m.comprados.remove(i)),
        }
        mudou = true;
    }
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        for (rot, dica, a) in [
            ("Gravar modelo", "Guarda os preços neste computador; a revisão anterior fica ao lado. Os preços não vão no arquivo da peça.", Acao::Gravar),
            ("Abrir modelo…", "Lê um modelo de custo de outro arquivo JSON.", Acao::Abrir),
            ("Exportar modelo…", "Grava uma cópia do modelo em outro arquivo JSON.", Acao::Exportar),
            ("Voltar ao exemplo", "Troca todos os preços pelos de fábrica. Nada é gravado até você usar Gravar modelo.", Acao::Exemplo),
        ] {
            if ui.button(tr(rot)).on_hover_text(tr(dica)).clicked() {
                *acao = Some(a);
            }
        }
    });
    mudou
}

/// A conta de uma peça: parcelas, pendências, avisos e total. Devolve se o modelo mudou.
fn conta(ui: &mut egui::Ui, c: &CustoItem, m: &mut ModeloCusto) -> bool {
    if c.fora {
        ui.label(tr("Peça de referência: fica fora da conta."));
        return false;
    }
    // nome e valor numa linha, a conta embaixo: cabe em qualquer largura do painel
    for l in &c.linhas {
        ui.add_space(2.);
        ui.horizontal(|ui| {
            let t = RichText::new(nome_da_linha(l));
            ui.label(if l.exemplo { t.color(crate::theme::st_warn()) } else { t }).on_hover_text(if l.exemplo { tr("Preço de exemplo: confirme o seu no modelo de custo.") } else { tr("Preço confirmado por você.") });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new(dinheiro(m, l.valor)).strong()));
        });
        ui.label(RichText::new(format!("{} {} × {} {}   =   {}", num(l.quantidade), l.unidade, m.moeda.simbolo, l.taxa.texto(sep()), conta_da_linha(l, c.pecas))).small().weak());
    }
    for a in &c.avisos {
        let t = match a {
            Aviso::SoMaterial => tr("Só o material entrou na conta: nenhum processo do modelo de custo se aplica a esta peça.").to_string(),
            Aviso::ProcessoDesligado(n) => format!("{n}: {}", tr("processo desligado no modelo de custo")),
        };
        ui.label(RichText::new(format!("⚠ {t}")).small().color(crate::theme::st_warn()));
    }
    let mut mudou = false;
    for p in &c.pendencias {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("✖ {}", texto_da_pendencia(p))).color(crate::theme::st_err()));
            let cabe = matches!(p, Pendencia::SemPreco { .. } | Pendencia::SemProcesso(_) | Pendencia::SemPrecoDeCompra(_));
            // linha que já existe com preço zero: a pessoa só preenche
            if cabe && acrescentar(&mut m.clone(), p) && ui.small_button(tr("Acrescentar ao modelo")).on_hover_text(tr("Cria a linha no modelo de custo, sem preço, para você preencher.")).clicked() {
                mudou |= acrescentar(m, p);
            }
        });
    }
    mudou
}

fn total(ui: &mut egui::Ui, m: &ModeloCusto, custo: Valor, margem: Valor, preco: Valor, pendentes: usize, lote: u32) {
    ui.separator();
    if pendentes > 0 {
        ui.label(RichText::new(format!("{} ({} {})", tr("Custo pendente"), pendentes, tr("peça(s) sem custo fechado"))).strong().color(crate::theme::st_err()));
        ui.label(RichText::new(format!("{}: {}", tr("O que já fecha soma"), dinheiro(m, custo))).small().weak());
        return;
    }
    egui::Grid::new("custo_total").num_columns(3).show(ui, |ui| {
        let n = u64::from(lote.max(1));
        let mut l = |r: String, v: Valor, forte: bool| {
            let e = |t: String| if forte { RichText::new(t).strong() } else { RichText::new(t) };
            ui.label(e(r));
            ui.label(e(dinheiro(m, v)));
            ui.label(RichText::new(if n > 1 { format!("{} {}", dinheiro(m, v.por(n)), tr("cada")) } else { String::new() }).small().weak());
            ui.end_row();
        };
        l(tr("Custo").into(), custo, true);
        l(format!("{} ({}%)", tr("Margem"), num(m.margem_pct)), margem, false);
        l(tr("Preço").into(), preco, true);
    });
}

fn aviso_exemplo(ui: &mut egui::Ui) {
    ui.label(RichText::new(format!("⚠ {}", tr("Há preços de exemplo nesta conta. Eles não são preços de mercado: confirme os seus no modelo de custo."))).color(crate::theme::st_warn()));
}

fn andamento(ui: &mut egui::Ui, e: &mut Estado) {
    if let Some((s, ctl)) = e.andando.clone() {
        ui.horizontal(|ui| {
            ui.spinner();
            let (f, t) = ctl.progresso();
            ui.label(if t > 1 { format!("{} {f}/{t}", tr("Medindo as peças")) } else { tr("Medindo a peça").to_string() });
            if ui.button(tr("Cancelar")).on_hover_text(tr("Para o levantamento das quantidades.")).clicked() {
                ctl.cancelar();
                e.andando = None;
                e.cancelado = Some(s);
            }
        });
    } else if e.cancelado == Some(e.assinatura) && ui.button(tr("Medir de novo")).on_hover_text(tr("Recalcula as quantidades no modelo 3D.")).clicked() {
        e.cancelado = None;
    }
}

/// Painel livre de custos: a peça aberta, ou a montagem na bancada dela.
pub fn painel(app: &mut App, ctx: &egui::Context, area: Rect) {
    use crate::paineis::{self, Parte};
    ST.with(|st| {
        let mut e = st.borrow_mut();
        // captura sem mouse: FENKRA_DEMO_CUSTOS abre o painel com o modelo de exemplo, sem ler o da pessoa
        if !std::mem::replace(&mut e.demo_lido, true) && std::env::var_os("FENKRA_DEMO_CUSTOS").is_some() {
            (e.aberto, e.na_lista, e.carregado, e.lote) = (true, true, true, 10);
        }
    });
    if !aberto() || (app.sem_peca_em_edicao() && !app.in_asm()) {
        return;
    }
    let posicao = app.settings.painel("custos", paineis::Encaixe::Direita);
    let montagem = app.in_asm();
    let mut acao = None;
    let mut aviso: Option<(String, bool)> = None;
    ST.with(|st| {
        let mut guarda = st.borrow_mut();
        let e = &mut *guarda;
        if let Some(a) = app.asm.as_ref().filter(|_| montagem) {
            e.acompanhar_montagem(ctx, &a.asm, a.dir().as_deref());
        } else {
            e.assinatura = assinatura_da_peca(app);
            let doc = &app.open.doc;
            e.acompanhar(ctx, || Pedido::Peca(Box::new(doc.clone())));
        }
        let c = e.custo();
        let mut fechar = false;
        let saida = paineis::mostrar_bancada(ctx, area, "custos", tr("Custos").to_string(), posicao, |ui, parte| {
            if parte == Parte::Rodape {
                ui.horizontal(|ui| {
                    if crate::barra_comando::botao_principal(ui, tr("✔ Concluir").to_string(), 100.).clicked() {
                        fechar = true;
                    }
                    if c.is_some() && ui.button(tr("💾 Exportar CSV…")).on_hover_text(tr("Grava a conta aberta numa planilha.")).clicked() {
                        acao = Some(Acao::Csv);
                    }
                });
                return;
            }
            if let Some(x) = &e.erro {
                ui.label(RichText::new(crate::i18n::tr_msg(&x).to_string()).color(crate::theme::st_err()));
            }
            ui.horizontal_wrapped(|ui| {
                if ui.add(dv(&mut e.lote).range(1..=1_000_000).rotulo(tr("Lote")).dica(tr("Quantas unidades são feitas de uma vez. O preparo de cada processo se divide por elas. Exemplo: 10."))).changed() {
                    e.linhas = None;
                }
                andamento(ui, e);
            });
            egui::ScrollArea::vertical().max_height(f32::INFINITY).show(ui, |ui| {
                if let Some(c) = &c {
                    if c.usa_exemplo() {
                        aviso_exemplo(ui);
                    }
                    // o resultado vem primeiro; a conta que leva a ele, embaixo
                    if c.pecas.iter().any(|p| !p.custo.fora) {
                        total(ui, &e.modelo, c.custo(), c.margem(), c.preco(), c.pendentes(), e.lote);
                        ui.separator();
                    }
                    let item = if montagem {
                        lista_da_montagem(ui, c, &e.modelo, &mut e.escolhida);
                        c.pecas.iter().find(|p| Some(&p.peca.key) == e.escolhida.as_ref())
                    } else {
                        c.pecas.first()
                    };
                    if let Some(p) = item {
                        if montagem {
                            ui.separator();
                            ui.label(RichText::new(&p.peca.nome).strong());
                        }
                        if conta(ui, &p.custo, &mut e.modelo) {
                            e.mudou_o_modelo();
                        }
                        let q = &p.peca.quantidades;
                        if q.furos_no_corte > 0 {
                            ui.label(RichText::new(format!("{} {}", q.furos_no_corte, tr("furo(s) já entram no corte da chapa"))).small().weak());
                        }
                    }
                }
                ui.add_space(6.);
                let titulo = format!("{}{}", tr("Modelo de custo"), if e.por_gravar { format!(" ({})", tr("não gravado")) } else { String::new() });
                let aberto = std::env::var("FENKRA_DEMO_CUSTOS").is_ok_and(|v| v == "modelo");
                egui::CollapsingHeader::new(titulo).id_salt("modelo_de_custo").default_open(aberto).show(ui, |ui| {
                    if editar_modelo(ui, &mut e.modelo, &mut acao) {
                        e.mudou_o_modelo();
                    }
                });
            });
        });
        if fechar {
            e.aberto = false;
        }
        if let Some(m) = saida.movido {
            // o X do painel encerra o comando
            if m.fechado {
                e.aberto = false;
            }
            app.settings.guardar_painel("custos", paineis::Posicao { fechado: false, ..m });
        }
        if let Some(a) = acao {
            aviso = executar(e, a, c.as_ref(), montagem);
        }
    });
    if let Some((t, erro)) = aviso {
        app.toast(t, erro);
    }
}

fn lista_da_montagem(ui: &mut egui::Ui, c: &CustoMontagem, m: &ModeloCusto, escolhida: &mut Option<String>) {
    if c.pecas.is_empty() {
        ui.label(tr("A montagem não tem peças."));
        return;
    }
    if escolhida.as_ref().is_none_or(|k| !c.pecas.iter().any(|p| &p.peca.key == k)) {
        *escolhida = c.pecas.first().map(|p| p.peca.key.clone());
    }
    ui.label(RichText::new(tr("Clique numa peça para ver a conta dela.")).small().weak());
    egui::Grid::new("custo_pecas").striped(true).num_columns(3).show(ui, |ui| {
        for h in ["Componente", "Qtd.", "Custo"] {
            ui.label(RichText::new(tr(h)).strong());
        }
        ui.end_row();
        for p in &c.pecas {
            let cfg = if p.peca.config.is_empty() { String::new() } else { format!(" [{}]", p.peca.config) };
            if ui.selectable_label(escolhida.as_ref() == Some(&p.peca.key), format!("{}{cfg}", p.peca.nome)).clicked() {
                *escolhida = Some(p.peca.key.clone());
            }
            ui.label(p.custo.pecas.max(p.peca.qtd).to_string());
            match p.custo.custo() {
                Some(v) => ui.label(dinheiro(m, v)),
                None if p.custo.fora => ui.label(RichText::new(tr("fora da conta")).weak()),
                None => ui.label(RichText::new(tr("pendente")).color(crate::theme::st_err())),
            };
            ui.end_row();
        }
    });
}

fn gravar_arquivo(p: &Path, t: &str) -> Option<(String, bool)> {
    // a marca de ordem de bytes faz a planilha ler os acentos
    let t = if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv")) { format!("\u{feff}{t}") } else { t.to_string() };
    Some(match std::fs::write(p, t) {
        Ok(()) => (format!("{}: {}", tr("Gravado"), p.display()), false),
        Err(x) => (format!("{}: {x}", p.display()), true),
    })
}

fn executar(e: &mut Estado, a: Acao, c: Option<&CustoMontagem>, montagem: bool) -> Option<(String, bool)> {
    let json = || crate::dialogo_dono::novo().add_filter("JSON", &["json"]);
    match a {
        Acao::Gravar => {
            let p = caminho_do_modelo()?;
            Some(match e.modelo.gravar(&p) {
                Ok(()) => {
                    (e.por_gravar, e.erro) = (false, None);
                    (format!("{} (rev. {}): {}", tr("Modelo de custo gravado"), e.modelo.revisao, p.display()), false)
                }
                Err(x) => (x, true),
            })
        }
        Acao::Abrir => {
            let p = json().pick_file()?;
            match ModeloCusto::abrir(&p) {
                Ok(m) => {
                    e.modelo = m;
                    e.erro = None;
                    e.mudou_o_modelo();
                    None
                }
                Err(x) => Some((x, true)),
            }
        }
        Acao::Exportar => gravar_arquivo(&json().set_file_name("modelo_de_custo.json").save_file()?, &e.modelo.para_json()),
        Acao::Exemplo => {
            e.modelo = ModeloCusto { revisao: e.modelo.revisao, ..ModeloCusto::de_exemplo() };
            e.mudou_o_modelo();
            None
        }
        Acao::Csv => {
            let p = crate::dialogo_dono::novo().add_filter("CSV", &["csv"]).set_file_name("custos.csv").save_file()?;
            gravar_arquivo(&p, &csv_dos_itens(c?, &e.modelo, montagem))
        }
    }
}

/// A conta aberta de cada peça, uma depois da outra.
fn csv_dos_itens(c: &CustoMontagem, m: &ModeloCusto, montagem: bool) -> String {
    let t = |s: &'static str| tr(s).to_string();
    let mut s = String::new();
    if c.usa_exemplo() {
        s += &format!("{}\n", fenkra_custos::campo_csv(tr("Há preços de exemplo nesta conta. Eles não são preços de mercado: confirme os seus no modelo de custo.")));
    }
    for p in &c.pecas {
        s += &format!("{};{}\n", fenkra_custos::campo_csv(&p.peca.nome), p.custo.pecas);
        s += &fenkra_custos::csv_do_item(&p.custo, m, &t);
        for x in &p.custo.pendencias {
            s += &format!("{};{}\n", tr("pendente"), fenkra_custos::campo_csv(&texto_da_pendencia(x)));
        }
        s.push('\n');
    }
    if montagem {
        let v = |x: Valor| if c.pendentes() > 0 { tr("pendente").to_string() } else { x.texto(',') };
        s += &format!("{};;;;{}\n{};;;;{}\n", tr("custo total"), v(c.custo()), tr("preço total"), v(c.preco()));
    }
    s
}

/// O que a lista de peças mostra de custo. Vive um quadro.
pub struct NaLista {
    pub linhas: Vec<CustoLinha>,
    pub total: CustoMontagem,
    modelo: ModeloCusto,
}

/// Chave "mostrar custo" da lista de peças e, com ela ligada, o custo de cada linha.
pub fn na_lista(ui: &mut egui::Ui, a: &Assembly, dir: Option<&Path>, rows: &[BomRow]) -> Option<NaLista> {
    ST.with(|st| {
        let mut guarda = st.borrow_mut();
        let e = &mut *guarda;
        let ctx = ui.ctx().clone();
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut e.na_lista, tr("Custo")).on_hover_text(tr("Mostra o custo de cada linha. As quantidades saem do modelo 3D de cada peça, então a primeira vez demora mais."));
            if !e.na_lista {
                return;
            }
            if ui.button(tr("Abrir a conta")).on_hover_text(tr("Abre o painel de custos, com a conta de cada peça e os preços.")).clicked() {
                e.aberto = true;
            }
            andamento(ui, e);
        });
        if !e.na_lista {
            return None;
        }
        e.acompanhar_montagem(&ctx, a, dir);
        let total = e.custo()?;
        let chave = resumo((e.assinatura, e.lote, rows.iter().map(|r| (&r.key, r.depth, r.qty)).collect::<Vec<_>>()));
        if e.linhas.as_ref().is_none_or(|(k, _)| *k != chave) {
            e.linhas = Some((chave, total.por_linha(dir, rows)));
        }
        let linhas = e.linhas.as_ref().map(|(_, l)| l.clone())?;
        Some(NaLista { linhas, total, modelo: e.modelo.clone() })
    })
}

impl NaLista {
    /// As duas células da linha: custo de uma unidade e custo da linha.
    pub fn celulas(&self, ui: &mut egui::Ui, i: usize) {
        let l = &self.linhas[i];
        match l.custo {
            Some(v) => {
                let cor = |t: String| if l.exemplo { RichText::new(t).color(crate::theme::st_warn()) } else { RichText::new(t) };
                let dica = if l.exemplo { tr("Tem preço de exemplo: confirme o seu no modelo de custo.") } else { tr("Só preços confirmados por você.") };
                ui.label(cor(dinheiro(&self.modelo, v.por(l.unidades)))).on_hover_text(dica);
                ui.horizontal(|ui| {
                    ui.label(cor(dinheiro(&self.modelo, v))).on_hover_text(dica);
                    // no lote e dentro de subconjunto, a linha vale mais unidades que a coluna Qtd.
                    ui.label(RichText::new(format!("{} {}", l.unidades, tr("un"))).small().weak()).on_hover_text(tr("Quantas unidades desta linha há no lote inteiro, contando os subconjuntos repetidos."));
                });
            }
            None if l.fora => {
                ui.label(RichText::new(tr("fora da conta")).weak());
                ui.label("");
            }
            None => {
                ui.label(RichText::new(tr("pendente")).color(crate::theme::st_err())).on_hover_text(format!("{}: {}", tr("Sem custo fechado"), l.pendentes.join(", ")));
                ui.label("");
            }
        }
    }

    pub fn total(&self, ui: &mut egui::Ui) {
        let c = &self.total;
        if c.usa_exemplo() {
            aviso_exemplo(ui);
        }
        if c.conjuntos > 1 {
            ui.label(RichText::new(format!("{}: {}", tr("Valores para o lote de montagens"), c.conjuntos)).small().weak());
        }
        total(ui, &self.modelo, c.custo(), c.margem(), c.preco(), c.pendentes(), c.conjuntos);
    }

    /// (custo de uma unidade, custo da linha) para o CSV; pendente sai escrito, nunca zero.
    pub fn csv(&self, i: usize) -> (String, String) {
        let l = &self.linhas[i];
        match l.custo {
            Some(v) => (v.por(l.unidades).texto(','), v.texto(',')),
            None => {
                let t = tr(if l.fora { "fora da conta" } else { "pendente" }).to_string();
                (t.clone(), t)
            }
        }
    }

    pub fn csv_total(&self) -> String {
        let c = &self.total;
        let v = |x: Valor| if c.pendentes() > 0 { tr("pendente").to_string() } else { x.texto(',') };
        let mut s = format!("{};;;;;;{}\n{};;;;;;{}\n", tr("custo total"), v(c.custo()), tr("preço total"), v(c.preco()));
        s += &format!("{};{}\n", tr("modelo de custo"), fenkra_custos::campo_csv(&format!("{} rev. {} ({})", self.modelo.nome, self.modelo.revisao, self.modelo.moeda.simbolo)));
        if c.usa_exemplo() {
            s += &format!("{}\n", fenkra_custos::campo_csv(tr("Há preços de exemplo nesta conta. Eles não são preços de mercado: confirme os seus no modelo de custo.")));
        }
        s
    }
}

/// Largura da chapa no começo e no fim da mídia de ajuda (mm).
pub const LARGURA_DA_MIDIA: [f64; 2] = [80., 200.];

/// Chapa dobrada de exemplo: base de `largura` × 50 mm e uma aba de 20 mm.
pub fn suporte(largura: f64) -> Document {
    use fenkra_core::{FeatureKind, OriginPlane, PlaneRef, SheetParams, Sketch, SketchData, SmFlange, SmWall};
    let mut chapa = Document::new("Suporte");
    chapa.props.pn = "CH-01".into();
    chapa.sheet = Some(SheetParams { thickness: "2".into(), radius: "2".into(), k: "0.44".into(), flat: false, ..Default::default() });
    let mut data = SketchData::default();
    {
        let mut al = || chapa.alloc();
        data.add_rect(&mut al, [0., 0.], [largura, 50.], false);
    }
    let sk = chapa.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
    chapa.add_feature(FeatureKind::SmWall(SmWall { sketch: sk, reverse: false, offset: String::new(), mid: false, surface: None }));
    chapa.add_feature(FeatureKind::SmFlange(SmFlange { edge: [largura, 25., 2.], length: "20".into(), angle: "90".into(), radius: None, off1: "0".into(), off2: "0".into(), flip: false, relief: None, relief_kind: 0, side: 0, miter: false, min_gap: true, edge_key: None }));
    chapa
}

/// Abre o painel com os preços de exemplo e lote 10, para a mídia de ajuda sair igual em qualquer máquina.
pub fn midia() {
    ST.with(|st| {
        let mut e = st.borrow_mut();
        (e.aberto, e.carregado, e.lote) = (true, true, 10);
    });
}

/// O levantamento do que está aberto ainda não chegou.
pub fn medindo() -> bool {
    ST.with(|st| {
        let e = st.borrow();
        e.andando.is_some() || e.medido.as_ref().is_none_or(|m| m.0 != e.assinatura)
    })
}

/// `FENKRA_DEMO_ASM=custos`: três apoios de chapa dobrada com quatro parafusos cada e um quadro de tubo,
/// com a lista de peças aberta no nível estruturado.
pub fn demo(st: &mut crate::asm_ui::AsmState) {
    use fenkra_core::{CornerMode, CurveRef, FeatureKind, PartType, PointRef, RefKind, SectionKind, StructMember};
    use fenkra_montagem::{NodeKind, Placement};
    let Some(dir) = st.dir() else { return };
    let chapa = suporte(100.);
    let mut tubo = Document::new("Quadro");
    tubo.props.pn = "ES-01".into();
    let l = CurveRef::Ref(tubo.add_geometry(RefKind::LinePoints { a: PointRef::Fixed([0., 200., 0.]), b: PointRef::Fixed([400., 200., 0.]), start: "0".into(), end: "0".into() }));
    let z = || "0".to_string();
    tubo.add_feature(FeatureKind::StructMember(StructMember {
        paths: vec![l],
        family: "Tubo quadrado".into(),
        designation: "40x3".into(),
        kind: SectionKind::TuboQuadrado,
        dims: vec!["40".into(), "3".into()],
        anchor: 0,
        angle: z(),
        off_x: z(),
        off_y: z(),
        ext1: z(),
        ext2: z(),
        corner: CornerMode::Nenhum,
        gap: z(),
        joints: vec![],
        material: String::new(),
        mirror: false,
        tube_bend: None,
        fit: Default::default(),
    }));
    let mut parafuso = Document::new("Parafuso M8");
    parafuso.props.pn = "PF-08".into();
    parafuso.props.part_type = PartType::Comprada;
    for (n, d) in [("suporte.fkp", &chapa), ("quadro.fkp", &tubo), ("parafuso.fkp", &parafuso)] {
        let _ = std::fs::write(dir.join(n), d.to_json());
    }
    let peca = |p: &str| NodeKind::Part { path: p.into() };
    let mut sub = Assembly::new("Apoio");
    sub.add_component("Suporte", peca("suporte.fkp"), Placement::default(), None);
    for i in 0..4 {
        sub.add_component(&format!("Parafuso {}", i + 1), peca("parafuso.fkp"), Placement::default(), None);
    }
    let _ = std::fs::write(dir.join("apoio.fka"), sub.to_json());
    let mut a = Assembly::new("Mesa");
    for i in 0..3 {
        a.add_component(&format!("Apoio {}", i + 1), NodeKind::SubAssembly { path: "apoio.fka".into() }, Placement { origin: [i as f64 * 160., 0., 0.], ..Default::default() }, None);
    }
    a.add_component("Quadro", peca("quadro.fkp"), Placement::default(), None);
    st.asm = a;
    st.bom_open = Some(BomLevel::Estruturada);
    st.dirty = true;
}

#[cfg(test)]
mod tests {
    use super::*;
    use fenkra_custos::{custear, Quantidades, Uso};

    #[test]
    fn dinheiro_separa_o_milhar_e_mantem_os_centavos() {
        let m = ModeloCusto::de_exemplo();
        assert_eq!(dinheiro(&m, Valor(123_456_789)), "R$ 1.234.567,89");
        assert_eq!(dinheiro(&m, Valor(5)), "R$ 0,05");
        assert_eq!(dinheiro(&m, Valor(100_000)), "R$ 1.000,00");
    }

    #[test]
    fn a_linha_acrescentada_nasce_sem_preco_e_o_item_segue_pendente() {
        let mut m = ModeloCusto::de_exemplo();
        let q = Quantidades { usos: vec![Uso { material: "Latão".into(), massa_kg: Some(1.), ..Default::default() }], ..Default::default() };
        let c = custear(&q, 1, &m);
        assert!(acrescentar(&mut m, &c.pendencias[0]));
        let c = custear(&q, 1, &m);
        assert!(c.pendente(), "preço em branco não vira zero");
        assert!(!acrescentar(&mut m, &c.pendencias[0]), "a linha já existe: não duplica");
        m.materiais.last_mut().unwrap().preco = Taxa(200_000);
        assert_eq!(custear(&q, 1, &m).custo(), Some(Valor(2200)));
    }

    #[test]
    fn csv_avisa_do_exemplo_e_escreve_pendente_no_total() {
        let m = ModeloCusto::de_exemplo();
        let p = |nome: &str, material: &str| PecaLevantada { key: nome.into(), nome: nome.into(), config: String::new(), qtd: 1, quantidades: Quantidades { usos: vec![Uso { material: material.into(), massa_kg: Some(1.), ..Default::default() }], ..Default::default() } };
        let t = csv_dos_itens(&custear_montagem(&[p("A", "Aço 1020"), p("B", "Latão")], 1, &m), &m, true);
        assert!(t.contains("preços de exemplo") && t.contains("custo total;;;;pendente") && t.contains("Latão"), "{t}");
        let t = csv_dos_itens(&custear_montagem(&[p("A", "Aço 1020")], 1, &m), &m, true);
        // 1 kg + 10% × 10,00 = 11,00; preço com 20% = 13,20
        assert!(t.contains("custo total;;;;11,00") && t.contains("preço total;;;;13,20"), "{t}");
    }
}
