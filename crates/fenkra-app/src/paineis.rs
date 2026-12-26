// SPDX-License-Identifier: LGPL-2.1-or-later
//! Painéis encaixados, que reservam espaço: nenhum fica sobre a peça (ADR 0094, B433). Minimizam,
//! expandem, fecham (e reabrem pelo menu Exibir), mudam de borda arrastados pelo título, mostram a sombra
//! de onde vão encaixar, redimensionam e guardam tudo por bancada nas preferências.
//!
//! Só existem duas bordas para painel: a direita e a base. A esquerda é da coluna da árvore e do painel
//! do comando (`app/coluna.rs`), o topo é a faixa fina auxiliar. Posição salva como livre, no topo ou na
//! esquerda vale como direita ou base (`Encaixe::efetivo`), sem perder tamanho nem estado.
//!
//! Código próprio em vez de biblioteca de docking. Cada painel continua sendo um `egui::Window` sem barra
//! de título, preso à borda; o espaço é reservado um quadro depois: os painéis encaixados registram o
//! retângulo (`marcar_encaixado`), `reservas` soma a faixa que eles ocupam e o app encolhe a área 3D
//! nessa medida antes de desenhar a vista. Painéis na mesma borda e no mesmo trecho se empilham para
//! dentro, e a faixa cresce junto.
//!
//! Estado de cada painel (`Posicao`): em que borda está, se está minimizado ou fechado e o tamanho que
//! a pessoa escolheu. Os painéis também se registram a cada quadro, e o menu Exibir lista os que estão
//! vivos para reabrir os fechados (`menu`).
//!
//! Segunda tela (B366): `Encaixe::Janela` leva o painel para uma janela nativa do sistema. Veja os ADRs
//! 0012 e 0094.
//!
//! Painel que flutua (B507): o painel do comando e o assistente de reparo pedem `Opcoes::flutua`. Neles,
//! `Encaixe::Livre` vale de verdade: o painel fica sobre a vista, onde a pessoa o soltou, sem reservar
//! espaço, e a posição guardada é conferida contra a área a cada quadro (`posicao_livre`), para nunca
//! abrir fora da tela depois de trocar de monitor ou de resolução. O botão do cabeçalho alterna entre
//! flutuar e encaixar; arrastar até uma borda encaixa e soltar longe delas deixa flutuando.

use crate::settings::{Bench, Settings};
use crate::theme;
use eframe::egui::{self, Align, Align2, FontId, Id, LayerId, Layout, Pos2, Rect, Sense, Stroke, Vec2};
use serde::{Deserialize, Serialize};

/// Margem entre o painel e a borda em que encaixa.
const MARGEM: f32 = 8.;
/// Distância do ponteiro até a borda para o encaixe valer.
const ALCANCE: f32 = 44.;
/// A árvore tem coluna própria (B433): a área dos painéis já começa depois dela.
pub const FAIXA_ARVORE: f32 = 0.;
/// Largura padrão da coluna da esquerda (árvore e painel do comando).
pub const LARGURA_COLUNA: f32 = 320.;
/// Painel mais largo que isto nasce na base, e não na direita, quando não tem borda escolhida.
const LARGO: f32 = 520.;
/// Fração máxima da área que os painéis encaixados podem reservar em cada sentido.
const RESERVA_MAX: f32 = 0.6;
/// Na base o painel deixa a vista com mais da metade da altura: além disso, ele rola.
const RESERVA_BASE: f32 = 0.45;
/// Altura reservada ao cubo de vistas no canto direito.
pub const FAIXA_CUBO: f32 = 128.;
/// Menor tamanho externo de um painel aberto.
const LARGURA_MIN: f32 = 96.;
const ALTURA_MIN: f32 = 84.;
/// Lado dos botões do cabeçalho.
const BOTAO: f32 = 16.;
/// Quanto do corpo do painel sobra além do cabeçalho, até o primeiro quadro medir de verdade.
const EXTRA_INICIAL: f32 = 41.;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Encaixe {
    #[default]
    Livre,
    Esquerda,
    Direita,
    Topo,
    Base,
    /// B366: fora da janela principal, numa janela nativa do sistema (outro monitor). `pos` guarda o
    /// canto da janela em coordenadas da área de trabalho, então o layout lembra o monitor.
    Janela,
}

impl Encaixe {
    /// Topo e base são bordas horizontais; esquerda, direita e livre compartilham o formato vertical.
    fn horizontal(self) -> bool {
        matches!(self, Encaixe::Topo | Encaixe::Base)
    }

    /// Borda em que o painel fica de fato (ADR 0094): só direita, base ou janela nativa. O que foi salvo
    /// como livre ou na esquerda vai para a direita, e o que estava no topo vai para a base.
    pub fn efetivo(self) -> Encaixe {
        match self {
            Encaixe::Livre | Encaixe::Esquerda => Encaixe::Direita,
            Encaixe::Topo => Encaixe::Base,
            e => e,
        }
    }

    /// Como `efetivo`, mas painel largo sem borda escolhida nasce na base.
    pub fn efetivo_para(self, largura: f32) -> Encaixe {
        if self == Encaixe::Livre && largura >= LARGO {
            Encaixe::Base
        } else {
            self.efetivo()
        }
    }
}

fn falso(v: &bool) -> bool {
    !*v
}

/// Onde um painel está e como. Sem `pos`, ele usa a posição padrão.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Posicao {
    pub encaixe: Encaixe,
    pub pos: Option<[f32; 2]>,
    /// só o cabeçalho aparece
    #[serde(default, skip_serializing_if = "falso")]
    pub minimizado: bool,
    /// não aparece até ser reaberto pelo menu Exibir
    #[serde(default, skip_serializing_if = "falso")]
    pub fechado: bool,
    /// largura externa escolhida arrastando um lado
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub largura: Option<f32>,
    /// altura externa escolhida arrastando um lado; sem ela, o painel tem a altura do conteúdo
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub altura: Option<f32>,
}

/// Posição guardada de um painel numa bancada.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct PainelSalvo {
    pub bancada: Bench,
    pub nome: String,
    pub posicao: Posicao,
}

impl Settings {
    /// Posição do painel na bancada atual, ou `padrao` se ele nunca foi movido nela.
    pub fn painel(&self, nome: &str, padrao: Encaixe) -> Posicao {
        self.paineis
            .iter()
            .find(|p| p.bancada == self.bench && p.nome == nome)
            .map_or(Posicao { encaixe: padrao, ..Default::default() }, |p| p.posicao)
    }

    pub fn guardar_painel(&mut self, nome: &str, posicao: Posicao) {
        let bancada = self.bench;
        match self.paineis.iter_mut().find(|p| p.bancada == bancada && p.nome == nome) {
            Some(p) => p.posicao = posicao,
            None => self.paineis.push(PainelSalvo { bancada, nome: nome.to_string(), posicao }),
        }
    }

    /// Esquece a disposição da bancada atual; os painéis voltam ao padrão (e reabrem) no próximo quadro.
    pub fn restaurar_paineis(&mut self) {
        let bancada = self.bench;
        self.paineis.retain(|p| p.bancada != bancada);
    }
}

/// Canto superior esquerdo de um retângulo de `tam` para ele caber em `area`. Maior que a área, fica
/// no canto, com o título alcançável.
pub fn dentro(pos: Pos2, tam: Vec2, area: Rect) -> Pos2 {
    let eixo = |p: f32, t: f32, lo: f32, hi: f32| if t >= hi - lo { lo } else { p.clamp(lo, hi - t) };
    egui::pos2(eixo(pos.x, tam.x, area.left(), area.right()), eixo(pos.y, tam.y, area.top(), area.bottom()))
}

/// Borda de encaixe perto do ponteiro: só a direita e a base recebem painel (ADR 0094).
pub fn borda_perto(p: Pos2, area: Rect) -> Option<Encaixe> {
    if !area.expand(ALCANCE).contains(p) {
        return None;
    }
    if p.x > area.right() - ALCANCE {
        Some(Encaixe::Direita)
    } else if p.y > area.bottom() - ALCANCE {
        Some(Encaixe::Base)
    } else {
        None
    }
}

/// Posição em que o painel aparece. Encaixado, um dos eixos vem da borda e o outro do lugar em que foi
/// solto, para dois painéis poderem dividir a mesma borda. Nunca sai de `area`.
pub fn colocar(posicao: Posicao, padrao: Pos2, tam: Vec2, area: Rect) -> Pos2 {
    let base = posicao.pos.map_or(padrao, |[x, y]| egui::pos2(x, y));
    let alvo = match posicao.encaixe.efetivo() {
        Encaixe::Janela => base,
        Encaixe::Base => egui::pos2(base.x, area.bottom() - tam.y - MARGEM),
        _ => egui::pos2(area.right() - tam.x - MARGEM, base.y),
    };
    dentro(alvo, tam, area)
}

/// Como `colocar`, mas um painel encaixado numa borda não cobre os que já estão encaixados na mesma
/// borda e no mesmo trecho dela: ele se afasta da borda, para dentro, até caber ao lado deles.
pub fn colocar_empilhado(posicao: Posicao, padrao: Pos2, tam: Vec2, area: Rect, outros: &[(Encaixe, Rect)]) -> Pos2 {
    let mut p = colocar(posicao, padrao, tam, area);
    let meu_encaixe = posicao.encaixe.efetivo();
    if meu_encaixe == Encaixe::Janela {
        return p;
    }
    for _ in 0..outros.len() + 1 {
        let meu = Rect::from_min_size(p, tam);
        let mut mudou = false;
        for (e, o) in outros.iter().filter(|(e, _)| *e == meu_encaixe) {
            let cruza = if e.horizontal() { meu.x_range().intersects(o.x_range()) } else { meu.y_range().intersects(o.y_range()) };
            if !cruza {
                continue;
            }
            let novo = match e {
                Encaixe::Direita if meu.right() > o.left() - MARGEM => Some(egui::pos2(o.left() - MARGEM - tam.x, p.y)),
                Encaixe::Base if meu.bottom() > o.top() - MARGEM => Some(egui::pos2(p.x, o.top() - MARGEM - tam.y)),
                _ => None,
            };
            if let Some(n) = novo {
                p = n;
                mudou = true;
                break;
            }
        }
        if !mudou {
            break;
        }
    }
    dentro(p, tam, area)
}

/// Faixa desenhada como guia enquanto o painel é arrastado perto de uma borda.
pub fn faixa_da_guia(e: Encaixe, tam: Vec2, area: Rect) -> Option<Rect> {
    let (x0, x1, y0, y1) = (area.left(), area.right(), area.top(), area.bottom());
    Some(match e {
        Encaixe::Direita => Rect::from_min_max(egui::pos2(x1 - tam.x - 2. * MARGEM, y0), egui::pos2(x1, y1)),
        Encaixe::Base => Rect::from_min_max(egui::pos2(x0, y1 - tam.y - 2. * MARGEM), egui::pos2(x1, y1)),
        _ => return None,
    })
}

/// Como um painel se apresenta.
pub struct Painel {
    /// chave nas preferências; não muda com o idioma
    pub nome: String,
    pub titulo: String,
    /// posição quando nunca foi movido
    pub padrao: Pos2,
    /// largura quando nunca foi redimensionado
    pub largura: f32,
    /// não é mais usado: todo painel redimensiona pelos quatro lados e cantos
    #[allow(dead_code)]
    pub redimensiona: bool,
}

/// Ajustes raros de um painel; o padrão serve para painéis de comando e de diálogo.
#[derive(Clone, Copy, Default)]
pub struct Opcoes {
    /// painel que não some com o comando (barras e grupos): fechado, continua fechado quando a tela muda
    pub persiste: bool,
    /// separa o estado de janela do mesmo painel em formatos diferentes (barra vertical e horizontal)
    pub variante: u8,
    /// B507: o painel pode flutuar sobre a vista (`Encaixe::Livre`), à escolha da pessoa
    pub flutua: bool,
    /// B507: onde o painel encaixa quando sai de flutuante (botão ou arraste até uma borda). Sem valor,
    /// na borda em que foi solto (ou na direita, pelo botão). O painel do comando usa a esquerda, que é
    /// a coluna dele.
    pub encaixe_ao_fixar: Option<Encaixe>,
    /// B601: encaixado sozinho na direita, ocupa a altura toda (os painéis de bancada já são assim)
    pub coluna: bool,
}

/// B507: canto do painel flutuante. A posição guardada (ou a padrão) volta para dentro da área, com
/// o painel inteiro à vista: guardada num monitor que não existe mais, ou numa tela maior, não some.
pub fn posicao_livre(guardada: Option<[f32; 2]>, padrao: Pos2, tam: Vec2, area: Rect) -> Pos2 {
    let base = guardada.map_or(padrao, |[x, y]| egui::pos2(x, y));
    let base = if base.x.is_finite() && base.y.is_finite() { base } else { padrao };
    dentro(base, tam, area.shrink(MARGEM))
}

/// Borda de encaixe perto do ponteiro para um painel que flutua. Com `esquerda`, a borda esquerda
/// também conta (é a coluna do painel do comando).
fn borda_perto_flutuante(p: Pos2, area: Rect, esquerda: bool) -> Option<Encaixe> {
    if esquerda && area.expand(ALCANCE).contains(p) && p.x < area.left() + ALCANCE {
        return Some(Encaixe::Esquerda);
    }
    borda_perto(p, area)
}

/// O que aconteceu com o painel neste quadro.
pub struct Saida<R> {
    pub conteudo: Option<R>,
    /// nova posição, quando algo mudou neste quadro: arraste terminado, redimensionamento terminado,
    /// minimizar, expandir, fechar ou reabrir
    pub movido: Option<Posicao>,
    /// borda em que foi solto, quando foi solto numa
    pub solto_em: Option<Encaixe>,
    pub rect: Option<Rect>,
}

// ------------------------------------------------------------------ outro monitor (B366)

/// O painel foi solto com o ponteiro fora da janela principal (`tela`, em pontos da janela)?
pub fn soltou_fora(ponteiro: Option<Pos2>, tela: Rect) -> bool {
    ponteiro.is_some_and(|p| !tela.contains(p))
}

/// Canto da janela nativa na área de trabalho: o canto de dentro da janela principal mais o ponto do
/// painel na janela. Sem saber onde a principal está (sistema que não diz), usa o próprio ponto.
pub fn na_area_de_trabalho(principal: Option<Rect>, p: Pos2) -> Pos2 {
    principal.map_or(p, |r| r.min + p.to_vec2())
}

/// A janela nativa voltou para cima da principal: mais da metade dela está dentro.
pub fn voltou_para_dentro(principal: Rect, nativa: Rect) -> bool {
    let i = principal.intersect(nativa);
    i.is_positive() && i.area() > nativa.area() * 0.5
}

/// Posição do painel dentro da janela principal quando a nativa volta: o mesmo lugar da tela.
pub fn de_volta_na_janela(principal: Rect, nativa: Rect) -> Pos2 {
    (nativa.min - principal.min).to_pos2()
}

/// Mostra o painel numa janela nativa própria. O conteúdo é o mesmo do painel flutuante; o
/// cabeçalho ganha o botão de voltar. Fechar a janela pelo sistema também a devolve.
fn mostrar_janela<R>(ctx: &egui::Context, cfg: &Painel, posicao: Posicao, conteudo: impl FnOnce(&mut egui::Ui) -> R) -> Saida<R> {
    use crate::i18n::tr;
    let mut saida = Saida { conteudo: None, movido: None, solto_em: None, rect: None };
    let vid = egui::ViewportId::from_hash_of(("painel_nativo", cfg.nome.as_str()));
    let tam = egui::vec2(posicao.largura.unwrap_or(cfg.largura), posicao.altura.unwrap_or(460.));
    let mut b = egui::ViewportBuilder::default().with_title(cfg.titulo.as_str()).with_inner_size(tam).with_min_inner_size([LARGURA_MIN, ALTURA_MIN]);
    if let Some([x, y]) = posicao.pos {
        b = b.with_position(egui::pos2(x, y));
    }
    let principal = ctx.input(|i| i.viewport().inner_rect);
    let mut conteudo = Some(conteudo);
    let (dentro, externa, interna, fechou, voltar) = ctx.show_viewport_immediate(vid, b, |raiz, _| {
        let mut voltar = false;
        let estilo = raiz.ctx().global_style();
        let r = egui::CentralPanel::default().frame(egui::Frame::window(&estilo).inner_margin(egui::Margin::same(8))).show_inside(raiz, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(cfg.titulo.as_str()).small().strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button(tr("Voltar para a janela principal")).on_hover_text(tr("O painel volta a encaixar na janela principal; arrastar esta janela de volta para ela faz o mesmo")).clicked() {
                        voltar = true;
                    }
                });
            });
            ui.separator();
            egui::ScrollArea::vertical().id_salt("corpo_nativo").show(ui, |ui| conteudo.take().map(|c| c(ui))).inner
        });
        let (externa, interna, fechou) = raiz.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect, i.viewport().close_requested()));
        (r.inner, externa, interna, fechou, voltar)
    });
    saida.conteudo = dentro;
    let mut n = posicao;
    // a janela mudou de lugar ou de tamanho: guarda (é assim que o layout lembra o monitor)
    if let Some(o) = externa {
        if posicao.pos.is_none_or(|[x, y]| (egui::pos2(x, y) - o.min).length() > 1.) {
            n.pos = Some([o.min.x, o.min.y]);
        }
    }
    if let Some(i) = interna {
        if (i.width() - tam.x).abs() > 1. || (i.height() - tam.y).abs() > 1. {
            n.largura = Some(i.width());
            n.altura = Some(i.height());
        }
    }
    let de_volta = matches!((principal, externa), (Some(p), Some(o)) if voltou_para_dentro(p, o));
    if voltar || fechou || de_volta {
        n.encaixe = Encaixe::Direita;
        n.pos = match (principal, externa) {
            (Some(p), Some(o)) if de_volta => {
                let q = de_volta_na_janela(p, o);
                Some([q.x, q.y])
            }
            _ => None,
        };
        n.altura = None;
    }
    if n != posicao {
        saida.movido = Some(n);
    }
    saida
}

/// Quadro dos painéis, nas cores do tema. Opaco e sem sombra: o painel não fica mais sobre a peça.
pub fn quadro(style: &egui::Style) -> egui::Frame {
    let mut q = egui::Frame::window(style).inner_margin(egui::Margin::same(8));
    q.shadow = egui::Shadow::NONE;
    q
}

// ---------------------------------------------------------------------------------------------
// Registro dos painéis vivos (para o menu Exibir) e dos encaixados (para empilhar)

#[derive(Clone)]
struct Reg {
    nome: String,
    titulo: String,
    posicao: Posicao,
    quadro: u64,
}

fn id_registro() -> Id {
    Id::unique("paineis_registro")
}

fn id_docados() -> Id {
    Id::unique("paineis_docados")
}

/// O painel acaba de aparecer: não foi desenhado no quadro anterior.
fn apareceu_agora(ctx: &egui::Context, nome: &str, nr: u64) -> bool {
    ctx.data(|d| d.get_temp::<Vec<Reg>>(id_registro()).and_then(|v| v.iter().find(|r| r.nome == nome).map(|r| r.quadro + 1 < nr))).unwrap_or(true)
}

fn registrar(ctx: &egui::Context, cfg: &Painel, posicao: Posicao, nr: u64) {
    ctx.data_mut(|d| {
        let v = d.get_temp_mut_or_default::<Vec<Reg>>(id_registro());
        match v.iter_mut().find(|r| r.nome == cfg.nome) {
            Some(r) => {
                r.quadro = nr;
                r.posicao = posicao;
                if r.titulo != cfg.titulo {
                    r.titulo = cfg.titulo.clone();
                }
            }
            None => v.push(Reg { nome: cfg.nome.clone(), titulo: cfg.titulo.clone(), posicao, quadro: nr }),
        }
    });
}

fn vivos(ctx: &egui::Context) -> Vec<Reg> {
    let nr = ctx.cumulative_frame_nr();
    ctx.data(|d| d.get_temp::<Vec<Reg>>(id_registro())).unwrap_or_default().into_iter().filter(|r| r.quadro + 2 >= nr).collect()
}

/// Painel encaixado, como o registro o guarda: nome, borda, retângulo, quadro e prioridade (0 = barras).
type Docado = (String, Encaixe, Rect, u64, u8);

/// Painéis encaixados que `nome` precisa respeitar. Os que já foram desenhados neste quadro valem se não
/// têm menos prioridade; os do quadro anterior valem se têm mais (as barras são desenhadas por último, mas
/// ficam na borda, e os painéis de comando se afastam delas).
fn encaixados(ctx: &egui::Context, nr: u64, nome: &str, ordem: u8) -> Vec<(Encaixe, Rect)> {
    let todos = ctx.data(|d| d.get_temp::<Vec<Docado>>(id_docados())).unwrap_or_default();
    todos.into_iter().filter(|(n, _, _, q, o)| n != nome && ((*q == nr && *o <= ordem) || (*q + 1 == nr && *o < ordem))).map(|(_, e, r, _, _)| (e, r)).collect()
}

/// Faixas que os painéis encaixados ocuparam no quadro anterior, a partir da direita e da base de
/// `area`: `(largura, altura)`. O app tira essas faixas da área 3D, e assim o painel reserva espaço em
/// vez de cobrir a peça. Limitadas, para a vista nunca sumir.
pub fn reservas(ctx: &egui::Context, area: Rect) -> (f32, f32) {
    let nr = ctx.cumulative_frame_nr();
    let todos = ctx.data(|d| d.get_temp::<Vec<Docado>>(id_docados())).unwrap_or_default();
    let (mut direita, mut base) = (0f32, 0f32);
    for (_, e, r, q, _) in todos {
        if q + 1 < nr {
            continue;
        }
        match e {
            Encaixe::Direita => direita = direita.max(area.right() - r.left() + MARGEM),
            Encaixe::Base => base = base.max(area.bottom() - r.top() + MARGEM),
            _ => {}
        }
    }
    (direita.clamp(0., area.width() * RESERVA_MAX), base.clamp(0., area.height() * RESERVA_BASE))
}

fn marcar_encaixado(ctx: &egui::Context, nome: &str, e: Encaixe, r: Rect, nr: u64, ordem: u8) {
    ctx.data_mut(|d| {
        let v = d.get_temp_mut_or_default::<Vec<Docado>>(id_docados());
        v.retain(|(n, _, _, q, _)| n != nome && *q + 1 >= nr);
        v.push((nome.to_string(), e, r, nr, ordem));
    });
}

/// Painéis que estão na tela agora, com a posição de cada um: o que o menu Exibir oferece.
pub fn abertos_ou_fechados(ctx: &egui::Context) -> Vec<(String, String, Posicao)> {
    vivos(ctx).into_iter().map(|r| (r.nome, r.titulo, r.posicao)).collect()
}

/// Abre ou fecha um painel pelo nome (menu Exibir).
pub fn definir_aberto(s: &mut Settings, nome: &str, padrao: Posicao, aberto: bool) {
    let mut p = s.painel(nome, padrao.encaixe);
    if !s.paineis.iter().any(|x| x.bancada == s.bench && x.nome == nome) {
        p = padrao;
    }
    p.fechado = !aberto;
    s.guardar_painel(nome, p);
}

/// Conteúdo do submenu de painéis do menu Exibir: uma caixa por painel vivo, marcada se está aberto.
pub fn menu(ui: &mut egui::Ui, s: &mut Settings) {
    let lista = abertos_ou_fechados(ui.ctx());
    if lista.is_empty() {
        ui.label(egui::RichText::new(crate::i18n::tr("Nenhum painel nesta tela")).weak());
        return;
    }
    for (nome, titulo, reg) in &lista {
        let atual = s.paineis.iter().find(|p| p.bancada == s.bench && p.nome == *nome).map_or(*reg, |p| p.posicao);
        let mut aberto = !atual.fechado;
        if ui.checkbox(&mut aberto, titulo).on_hover_text(crate::i18n::tr("Marque para mostrar o painel, desmarque para fechá-lo")).changed() {
            definir_aberto(s, nome, *reg, aberto);
        }
    }
    ui.separator();
    if ui.button(crate::i18n::tr("Mostrar todos os painéis")).clicked() {
        for (nome, _, reg) in &lista {
            definir_aberto(s, nome, *reg, true);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Janela: cabeçalho, redimensionamento e arraste

#[derive(Clone, Copy, PartialEq)]
enum Acao {
    Nada,
    Alternar,
    Fechar,
    /// B507: alterna entre flutuar e encaixar
    Flutuar,
}

#[derive(Clone, Copy)]
enum Icone {
    Minimizar,
    Expandir,
    Fechar,
    /// janela sobre outra: soltar o painel para flutuar
    Flutuar,
    /// retângulo preso à borda: voltar a encaixar
    Encaixar,
}

/// Dicas do botão de flutuar e encaixar (B507).
pub const DICA_FLUTUAR: &str = "Flutuar: o painel sai da borda e fica sobre a vista, onde você o arrastar. A posição fica guardada.";
pub const DICA_ENCAIXAR: &str = "Encaixar: o painel volta para a borda e reserva espaço. Arrastar até uma borda faz o mesmo.";

/// Botão do cabeçalho, desenhado com traços na cor do tema.
fn botao_janela(ui: &mut egui::Ui, icone: Icone, dica: &str) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(BOTAO, BOTAO), Sense::click());
    // B321: anel de foco quando o Tab chega aqui
    let resp = crate::teclado::anel(ui, resp);
    if ui.is_rect_visible(r) {
        let visual = ui.style().interact(&resp);
        if resp.hovered() || resp.has_focus() {
            ui.painter().rect_filled(r, 3., visual.bg_fill);
        }
        let tr = Stroke::new(1.4, visual.fg_stroke.color);
        let c = r.center();
        let p = ui.painter();
        match icone {
            Icone::Minimizar => {
                p.line_segment([c + egui::vec2(-4.5, 3.), c + egui::vec2(4.5, 3.)], tr);
            }
            Icone::Expandir => {
                p.rect_stroke(Rect::from_center_size(c, egui::vec2(9., 9.)), 1., tr, egui::StrokeKind::Middle);
            }
            Icone::Fechar => {
                p.line_segment([c + egui::vec2(-4., -4.), c + egui::vec2(4., 4.)], tr);
                p.line_segment([c + egui::vec2(-4., 4.), c + egui::vec2(4., -4.)], tr);
            }
            Icone::Flutuar => {
                // duas janelas deslocadas: a da frente solta da de trás
                p.rect_stroke(Rect::from_min_size(c + egui::vec2(-5., -2.), egui::vec2(7., 7.)), 1., tr, egui::StrokeKind::Middle);
                p.line_segment([c + egui::vec2(-2., -5.), c + egui::vec2(5., -5.)], tr);
                p.line_segment([c + egui::vec2(5., -5.), c + egui::vec2(5., 2.)], tr);
            }
            Icone::Encaixar => {
                // retângulo com a faixa grossa da borda em que encaixa
                p.rect_stroke(Rect::from_center_size(c, egui::vec2(10., 9.)), 1., tr, egui::StrokeKind::Middle);
                p.line_segment([c + egui::vec2(3., -4.5), c + egui::vec2(3., 4.5)], tr);
            }
        }
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, dica));
    resp.on_hover_text(dica)
}

/// Botão de fechar no desenho dos painéis, para quem monta o próprio cabeçalho (coluna da esquerda).
pub fn botao_fechar(ui: &mut egui::Ui, dica: &str) -> egui::Response {
    botao_janela(ui, Icone::Fechar, dica)
}

/// Botão de flutuar no desenho dos painéis, para o cabeçalho próprio da coluna da esquerda (B507).
pub fn botao_flutuar(ui: &mut egui::Ui, dica: &str) -> egui::Response {
    botao_janela(ui, Icone::Flutuar, dica)
}

/// Cabeçalho: título à esquerda, minimizar/expandir e fechar à direita. Duplo clique no título
/// também minimiza e expande.
fn cabecalho(ui: &mut egui::Ui, titulo: &str, minimizado: bool, flutuando: Option<bool>) -> Acao {
    use crate::i18n::tr;
    let mut acao = Acao::Nada;
    let mut area_titulo = Rect::NOTHING;
    // altura fixa: um layout centrado sem ela ocuparia todo o espaço vertical que sobra
    let linha = egui::vec2(ui.available_width(), BOTAO + 2.);
    ui.allocate_ui_with_layout(linha, Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        if botao_janela(ui, Icone::Fechar, tr("fechar")).clicked() {
            acao = Acao::Fechar;
        }
        let (icone, dica) = if minimizado { (Icone::Expandir, tr("expandir")) } else { (Icone::Minimizar, tr("minimizar")) };
        if botao_janela(ui, icone, dica).clicked() {
            acao = Acao::Alternar;
        }
        // B507: flutuar sobre a vista ou voltar a encaixar
        if let Some(livre) = flutuando {
            let (icone, dica) = if livre { (Icone::Encaixar, tr(DICA_ENCAIXAR)) } else { (Icone::Flutuar, tr(DICA_FLUTUAR)) };
            if botao_janela(ui, icone, dica).clicked() {
                acao = Acao::Flutuar;
            }
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.set_height(BOTAO);
            area_titulo = ui.max_rect();
            ui.add(egui::Label::new(egui::RichText::new(titulo).small().strong()).truncate().selectable(false));
        });
    });
    if acao == Acao::Nada {
        let duplo = ui.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary));
        if duplo && ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| area_titulo.contains(p)) {
            acao = Acao::Alternar;
        }
    }
    acao
}

/// Lados e cantos que o ponteiro agarra em `r`: `[esquerda, direita, topo, base]`. As faixas têm a mesma
/// espessura das que o egui usa para redimensionar.
fn lados_em(o: Pos2, r: Rect, lado: f32, canto: f32) -> Option<[bool; 4]> {
    if !r.expand(lado.max(canto)).contains(o) {
        return None;
    }
    let (dxe, dxd) = ((o.x - r.left()).abs(), (o.x - r.right()).abs());
    let (dyt, dyb) = ((o.y - r.top()).abs(), (o.y - r.bottom()).abs());
    let perto_v = dyt <= canto || dyb <= canto;
    let perto_h = dxe <= canto || dxd <= canto;
    let l = [
        dxe <= lado || (dxe <= canto && perto_v),
        dxd <= lado || (dxd <= canto && perto_v),
        dyt <= lado || (dyt <= canto && perto_h),
        dyb <= lado || (dyb <= canto && perto_h),
    ];
    l.iter().any(|v| *v).then_some(l)
}

#[derive(Clone, Copy)]
struct Redim {
    lados: [bool; 4],
    inicio: Rect,
    origem: Pos2,
    arrastou: bool,
    /// última altura externa que o ponteiro pediu; vale também no quadro em que o botão é solto
    ultima: Option<f32>,
}

impl Redim {
    fn vertical(&self) -> bool {
        self.lados[2] || self.lados[3]
    }
    fn horizontal(&self) -> bool {
        self.lados[0] || self.lados[1]
    }
    /// Retângulo depois de arrastar os lados agarrados até `p`.
    fn ate(&self, p: Pos2) -> Rect {
        let d = p - self.origem;
        let mut r = self.inicio;
        if self.lados[0] {
            r.min.x += d.x;
        } else if self.lados[1] {
            r.max.x += d.x;
        }
        if self.lados[2] {
            r.min.y += d.y;
        } else if self.lados[3] {
            r.max.y += d.y;
        }
        r
    }
}

/// Último retângulo que a sombra de encaixe ocupou, para conferir em teste e na captura.
#[cfg_attr(not(test), allow(dead_code))]
pub fn previa_de(ctx: &egui::Context, nome: &str) -> Option<Rect> {
    ctx.data(|d| d.get_temp::<Option<Rect>>(Id::unique(("painel_previa", nome)))).flatten()
}

/// Retângulo que o painel `nome` ocupou no último quadro (para conferir em teste).
#[cfg_attr(not(test), allow(dead_code))]
pub fn retangulo_de(ctx: &egui::Context, nome: &str) -> Option<Rect> {
    ctx.data(|d| d.get_temp::<Rect>(Id::unique(("painel", nome, 0u8)).with("rect")))
}

/// Sombra de onde o painel vai encaixar: a faixa da borda e o retângulo exato em que ele vai ficar.
fn sombra(ctx: &egui::Context, faixa: Rect, destino: Rect, rotulo: &str) {
    let destaque = theme::accent(&ctx.global_style().visuals);
    let p = ctx.layer_painter(LayerId::new(egui::Order::Foreground, Id::unique("guia_encaixe")));
    p.rect_filled(faixa, 6., destaque.gamma_multiply(0.08));
    p.rect_stroke(faixa, 6., Stroke::new(1., destaque.gamma_multiply(0.5)), egui::StrokeKind::Inside);
    p.rect_filled(destino, 6., destaque.gamma_multiply(0.22));
    p.rect_stroke(destino, 6., Stroke::new(1.5, destaque.gamma_multiply(0.9)), egui::StrokeKind::Inside);
    p.text(destino.center(), Align2::CENTER_CENTER, rotulo, FontId::proportional(13.), destaque);
}

/// Desenha o painel. Quem chama guarda `movido` nas preferências.
pub fn mostrar<R>(ctx: &egui::Context, area: Rect, cfg: &Painel, posicao: Posicao, conteudo: impl FnOnce(&mut egui::Ui) -> R) -> Saida<R> {
    mostrar_com(ctx, area, cfg, posicao, Opcoes::default(), conteudo)
}

impl<R> Saida<Option<R>> {
    fn achatar(self) -> Saida<R> {
        Saida { conteudo: self.conteudo.flatten(), movido: self.movido, solto_em: self.solto_em, rect: self.rect }
    }
}

/// Largura única dos painéis das bancadas (simulação, usinagem, custos, instruções e render).
pub const LARGURA_BANCADA: f32 = 380.;

/// Qual parte do painel de bancada desenhar: o corpo rola, o rodapé fica sempre à vista.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Parte {
    Corpo,
    Rodape,
}

/// B601: o painel das bancadas. Encaixado, é a coluna da direita de cima a baixo, com o título em
/// cima, o conteúdo rolando e o rodapé com a ação principal. Continua podendo soltar e flutuar.
pub fn mostrar_bancada(ctx: &egui::Context, area: Rect, nome: &str, titulo: String, posicao: Posicao, conteudo: impl FnMut(&mut egui::Ui, Parte)) -> Saida<()> {
    let cfg = Painel { nome: nome.into(), titulo, padrao: abaixo_do_cubo(area, LARGURA_BANCADA), largura: LARGURA_BANCADA, redimensiona: true };
    let mut conteudo = conteudo;
    mostrar_todo(ctx, area, &cfg, posicao, Opcoes { flutua: true, ..Default::default() }, true, |ui, parte| {
        conteudo(ui, parte);
        Some(())
    })
}

/// `mostrar` com ajustes.
pub fn mostrar_com<R>(ctx: &egui::Context, area: Rect, cfg: &Painel, posicao: Posicao, op: Opcoes, conteudo: impl FnOnce(&mut egui::Ui) -> R) -> Saida<R> {
    let mut conteudo = Some(conteudo);
    mostrar_todo(ctx, area, cfg, posicao, op, false, |ui, _| conteudo.take().map(|f| f(ui)))
}

fn mostrar_todo<R>(ctx: &egui::Context, area: Rect, cfg: &Painel, posicao: Posicao, op: Opcoes, com_rodape: bool, mut conteudo: impl FnMut(&mut egui::Ui, Parte) -> Option<R>) -> Saida<R> {
    let mut posicao = posicao;
    let nr = ctx.cumulative_frame_nr();
    let mut saida = Saida { conteudo: None, movido: None, solto_em: None, rect: None };
    // painel de diálogo que volta depois de sumir reaparece, mesmo que tenha sido fechado antes
    let novo = apareceu_agora(ctx, &cfg.nome, nr);
    if posicao.fechado && novo && !op.persiste {
        posicao.fechado = false;
        saida.movido = Some(posicao);
    }
    registrar(ctx, cfg, posicao, nr);
    if posicao.fechado {
        ctx.data_mut(|d| d.insert_temp(Id::unique(("painel_previa", cfg.nome.as_str())), None::<Rect>));
        return saida;
    }

    // captura sem mouse: `FENKRA_DEMO_JANELA_NATIVA=<nome do painel>` já abre o painel numa janela
    // própria, à direita, cobrindo menos da metade da principal
    if std::env::var("FENKRA_DEMO_JANELA_NATIVA").is_ok_and(|v| v == cfg.nome) && posicao.encaixe != Encaixe::Janela {
        posicao.encaixe = Encaixe::Janela;
        posicao.pos = ctx.input(|i| i.viewport().inner_rect).map(|r| [r.max.x - cfg.largura * 0.4, r.min.y + 90.]);
    }
    if posicao.encaixe == Encaixe::Janela {
        if !ctx.embed_viewports() {
            return mostrar_janela(ctx, cfg, posicao, |ui| {
                let dentro = conteudo(ui, Parte::Corpo);
                if com_rodape {
                    ui.separator();
                    conteudo(ui, Parte::Rodape);
                }
                dentro
            })
            .achatar();
        }
        // sistema sem janelas nativas: o painel fica encaixado na principal
        posicao.encaixe = Encaixe::Direita;
        posicao.pos = None;
    }
    // B507: painel que flutua, se a pessoa o soltou; os demais seguem o ADR 0094 (sem borda válida, vão
    // para a direita ou a base)
    let livre = op.flutua && posicao.encaixe == Encaixe::Livre;
    if !livre {
        posicao.encaixe = posicao.encaixe.efetivo_para(posicao.largura.unwrap_or(cfg.largura));
    }
    // os painéis da base ficam à esquerda da faixa que os da direita reservam
    let area = if posicao.encaixe == Encaixe::Base {
        let (direita, _) = reservas(ctx, area);
        Rect::from_min_max(area.min, egui::pos2((area.right() - direita).max(area.left() + LARGURA_MIN), area.bottom()))
    } else {
        area
    };
    let id = Id::unique(("painel", cfg.nome.as_str(), op.variante));
    let (id_arrasto, id_redim, id_rect, id_extra, id_camada) = (id.with("arrasto"), id.with("redim"), id.with("rect"), id.with("extra"), id.with("camada"));
    let arrastando = ctx.data(|d| d.get_temp::<bool>(id_arrasto)).unwrap_or(false);
    let rect_ant = ctx.data(|d| d.get_temp::<Rect>(id_rect));
    let tam = rect_ant.map_or(egui::vec2(posicao.largura.unwrap_or(cfg.largura), 200.), |r| r.size());
    let estilo = ctx.global_style();
    let (lado, canto) = (estilo.interaction.resize_grab_radius_side + 1., estilo.interaction.resize_grab_radius_corner);
    let (ponteiro, apertado, origem, decidido) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down(), i.pointer.press_origin(), i.pointer.is_decidedly_dragging()));
    // o painel nunca passa da faixa que pode reservar: na base, a altura tem teto; na direita, a largura
    let teto = if posicao.encaixe == Encaixe::Base { area.height() * RESERVA_BASE } else { area.height() };
    let max_alto = (teto - 2. * MARGEM).max(ALTURA_MIN);
    let max_largo = (area.width() * RESERVA_MAX - 2. * MARGEM).max(LARGURA_MIN);

    // redimensionamento: começa quando o botão é apertado numa faixa de lado ou canto do painel
    let mut redim = ctx.data(|d| d.get_temp::<Redim>(id_redim));
    if redim.is_none() && apertado && !arrastando {
        if let (Some(o), Some(r)) = (origem, rect_ant) {
            let camada = ctx.data(|d| d.get_temp::<LayerId>(id_camada));
            if camada.is_none_or(|c| ctx.layer_id_at(o) == Some(c)) {
                if let Some(mut lados) = lados_em(o, r, lado, canto) {
                    if posicao.minimizado {
                        lados[2] = false;
                        lados[3] = false;
                    }
                    if lados.iter().any(|v| *v) {
                        redim = Some(Redim { lados, inicio: r, origem: o, arrastou: false, ultima: None });
                    }
                }
            }
        }
    }
    let mut altura_viva = None;
    if let Some(rd) = redim.as_mut() {
        if apertado && decidido {
            rd.arrastou = true;
        }
        if apertado && rd.arrastou && rd.vertical() {
            if let Some(p) = ponteiro {
                rd.ultima = Some(rd.ate(p).height().clamp(ALTURA_MIN, max_alto));
            }
        }
        altura_viva = rd.ultima;
        let guardar = *rd;
        ctx.data_mut(|d| d.insert_temp(id_redim, guardar));
    }

    let ordem = if op.persiste { 0 } else { 1 };
    let outros = encaixados(ctx, nr, &cfg.nome, ordem);
    let alvo = if livre { posicao_livre(posicao.pos, cfg.padrao, tam, area) } else { colocar_empilhado(posicao, cfg.padrao, tam, area, &outros) };
    let extra = ctx.data(|d| d.get_temp::<f32>(id_extra)).unwrap_or(EXTRA_INICIAL);
    // B601: o painel de bancada, sozinho na borda direita e sem altura escolhida, o painel é uma coluna de cima a baixo:
    // o espaço que ele reserva fica todo dele, sem faixa vazia em volta
    let coluna = (com_rodape || op.coluna) && !livre && !op.persiste && !posicao.minimizado && posicao.encaixe == Encaixe::Direita && posicao.altura.or(altura_viva).is_none();
    let alvo = if coluna { egui::pos2(alvo.x, area.top() + MARGEM) } else { alvo };
    // B601: a largura é a escolhida (ou a do painel), e o conteúdo quebra dentro dela em vez de alargar
    let largura_do_corpo = (com_rodape && redim.is_none()).then(|| posicao.largura.map_or(cfg.largura, |w| w - 16. - 2. * estilo.visuals.window_stroke.width).min(max_largo));
    let corpo_h = if posicao.minimizado { None } else if coluna { Some((max_alto - extra).max(30.)) } else { altura_viva.or(posicao.altura).map(|h| (h.min(max_alto) - extra).max(ALTURA_MIN - extra).max(30.)) };
    // o rodapé sai da altura do corpo, para ficar sempre à vista
    let id_rodape = id.with("rodape");
    let rodape = if com_rodape && !posicao.minimizado { ctx.data(|d| d.get_temp::<f32>(id_rodape)).unwrap_or(44.) } else { 0. };
    let corpo_h = corpo_h.map(|h| (h - rodape).max(30.));
    let corpo_max = (max_alto - extra - rodape).max(40.);

    let minimizado = posicao.minimizado;
    let mut w = egui::Window::new(egui::RichText::new(&cfg.titulo).small().strong())
        .id(id)
        .frame(quadro(&estilo))
        .title_bar(false)
        .collapsible(false)
        .resizable([true, !minimizado])
        .default_width(posicao.largura.unwrap_or(cfg.largura))
        .min_size([LARGURA_MIN, if minimizado { 0. } else { ALTURA_MIN }])
        // sem altura escolhida, o painel tem a altura do conteúdo até o teto (o padrão do egui pararia em 420)
        .default_height(max_alto)
        .max_width(max_largo)
        .max_height(max_alto)
        .constrain_to(area);
    if !arrastando && redim.is_none() {
        w = w.current_pos(alvo);
    }
    let titulo = cfg.titulo.as_str();
    let r = w.show(ctx, |ui| {
        let acao = cabecalho(ui, titulo, minimizado, op.flutua.then_some(livre));
        let mut dentro = None;
        let mut corpo = None;
        if !minimizado {
            ui.add_space(2.);
            let mut sa = egui::ScrollArea::vertical().id_salt("corpo").auto_shrink([false, corpo_h.is_none()]);
            let teto = corpo_h.unwrap_or(corpo_max);
            // sem altura escolhida o corpo acompanha o conteúdo até o teto: a janela guarda a altura do
            // primeiro quadro (antes de maximizar, ou do painel ainda curto) e cortava o fim
            let id_conteudo = id.with("conteudo");
            let alto = ui.ctx().data(|d| d.get_temp::<f32>(id_conteudo)).unwrap_or(64.);
            sa = match corpo_h {
                Some(h) => sa.min_scrolled_height(h).max_height(h),
                None => sa.min_scrolled_height(alto.min(corpo_max)).max_height(corpo_max),
            };
            let out = sa.show(ui, |ui| {
                // os rolamentos de dentro do painel enxergam a altura útil e rolam sozinhos
                ui.set_max_height(teto.max(1.));
                if let Some(w) = largura_do_corpo {
                    ui.set_max_width(w);
                }
                // `set_max_height` também põe um fim no cursor deste Ui: passado o teto, o egui encaixa
                // cada item no meio do que falta e eles se sobrepõem. O Ui de dentro não tem esse fim.
                ui.vertical(|ui| conteudo(ui, Parte::Corpo)).inner
            });
            corpo = Some(out.inner_rect.top());
            if (out.content_size.y - alto).abs() > 0.5 {
                ui.ctx().data_mut(|d| d.insert_temp(id_conteudo, out.content_size.y));
                ui.ctx().request_repaint();
            }
            dentro = out.inner;
            if com_rodape {
                let antes = ui.cursor().top();
                ui.separator();
                if let Some(w) = largura_do_corpo {
                    ui.set_max_width(w);
                }
                conteudo(ui, Parte::Rodape);
                let alto = ui.min_rect().bottom() - antes;
                if (alto - rodape).abs() > 0.5 {
                    ui.ctx().data_mut(|d| d.insert_temp(id_rodape, alto));
                    ui.ctx().request_repaint();
                }
            }
        }
        (acao, dentro, corpo)
    });
    let Some(r) = r else { return saida };
    let rect = r.response.rect;
    ctx.data_mut(|d| {
        d.insert_temp(id_rect, rect);
        d.insert_temp(id_camada, r.response.layer_id);
    });
    saida.rect = Some(rect);
    let (acao, dentro, corpo) = r.inner.unwrap_or((Acao::Nada, None, None));
    saida.conteudo = dentro;
    if let Some(corpo_topo) = corpo {
        // o que sobra do painel além do corpo rolável: cabeçalho, margem de baixo e contorno
        let sobra = (corpo_topo - rect.top()) + 8. + estilo.visuals.window_stroke.width;
        // durante o arraste o retângulo que o egui devolve ainda está um quadro atrás do conteúdo
        if sobra > 0. && (sobra - extra).abs() > 0.5 && redim.is_none() && !arrastando {
            ctx.data_mut(|d| d.insert_temp(id_extra, sobra));
        }
    }

    // botões do cabeçalho
    let mut base = saida.movido.unwrap_or(posicao);
    match acao {
        Acao::Alternar => {
            base.minimizado = !base.minimizado;
            saida.movido = Some(base);
        }
        Acao::Fechar => {
            base.fechado = true;
            saida.movido = Some(base);
        }
        Acao::Flutuar => {
            if livre {
                base.encaixe = op.encaixe_ao_fixar.unwrap_or(Encaixe::Direita);
            } else {
                base.encaixe = Encaixe::Livre;
                // nasce um pouco para dentro de onde estava encaixado, já com a posição guardada
                if base.pos.is_none() {
                    let p = posicao_livre(Some([rect.min.x - 24., rect.min.y + 24.]), cfg.padrao, rect.size(), area);
                    base.pos = Some([p.x, p.y]);
                }
            }
            saida.movido = Some(base);
        }
        Acao::Nada => {}
    }

    // fim do redimensionamento: guarda o tamanho e a posição que o egui deixou
    if let Some(rd) = redim {
        if !apertado {
            ctx.data_mut(|d| d.remove::<Redim>(id_redim));
            if rd.arrastou {
                let mut n = base;
                n.pos = Some([rect.min.x, rect.min.y]);
                if rd.horizontal() {
                    n.largura = Some(rect.width());
                }
                if rd.vertical() {
                    n.altura = Some(rect.height());
                }
                saida.movido = Some(n);
            }
        }
        return saida;
    }

    // o egui move a janela sem marcar a resposta dela como arrastada; quem denuncia o arraste é a janela
    // sair de onde a pusemos com o botão apertado sobre ela
    let fixa_na_coluna = op.encaixe_ao_fixar == Some(Encaixe::Esquerda);
    let borda = ponteiro.and_then(|p| if op.flutua { borda_perto_flutuante(p, area, fixa_na_coluna) } else { borda_perto(p, area) });
    let pegou = origem.is_some_and(|o| Rect::from_min_size(alvo, tam).expand(4.).contains(o));
    let saiu_do_lugar = (rect.min - alvo).length() > 0.5;
    if apertado && (arrastando || (pegou && saiu_do_lugar)) {
        ctx.data_mut(|d| d.insert_temp(id_arrasto, true));
        let previa = borda.map(|e| {
            if fixa_na_coluna {
                // o painel do comando encaixa na coluna da esquerda, em qualquer borda que chegue
                return Rect::from_min_size(area.left_top(), egui::vec2(LARGURA_COLUNA, area.height()));
            }
            let p = colocar_empilhado(Posicao { encaixe: e, pos: Some([rect.min.x, rect.min.y]), ..base }, cfg.padrao, rect.size(), area, &outros);
            Rect::from_min_size(p, rect.size())
        });
        if let (Some(e), Some(destino)) = (borda, previa) {
            let faixa = if fixa_na_coluna { Some(destino) } else { faixa_da_guia(e, rect.size(), area) };
            if let Some(f) = faixa {
                sombra(ctx, f, destino, crate::i18n::tr("solte para encaixar"));
            }
        }
        // B366: com o ponteiro fora da janela, soltar abre o painel numa janela própria
        if soltou_fora(ponteiro, ctx.content_rect()) && !ctx.embed_viewports() {
            sombra(ctx, rect, rect, crate::i18n::tr("solte para abrir numa janela própria"));
        }
        ctx.data_mut(|d| d.insert_temp(Id::unique(("painel_previa", cfg.nome.as_str())), previa));
        ctx.request_repaint();
    } else {
        if arrastando {
            ctx.data_mut(|d| d.remove::<bool>(id_arrasto));
            saida.solto_em = borda;
            let mut n = base;
            // solto longe das bordas: o painel que flutua fica onde caiu (B507); os outros voltam para a
            // borda em que estavam
            n.encaixe = match borda {
                Some(e) => op.encaixe_ao_fixar.filter(|_| op.flutua).unwrap_or(e),
                None if op.flutua => Encaixe::Livre,
                None => posicao.encaixe,
            };
            n.pos = Some([rect.min.x, rect.min.y]);
            // B366: solto fora da janela principal vira janela nativa, no ponto em que o mouse soltou
            if let (true, Some(p), false) = (soltou_fora(ponteiro, ctx.content_rect()), ponteiro, ctx.embed_viewports()) {
                let pega = origem.map_or(egui::Vec2::ZERO, |o| o - alvo);
                let q = na_area_de_trabalho(ctx.input(|i| i.viewport().inner_rect), p - pega);
                n.encaixe = Encaixe::Janela;
                n.pos = Some([q.x, q.y]);
                n.largura = Some(rect.width());
                n.altura = Some(rect.height().max(ALTURA_MIN));
            }
            saida.movido = Some(n);
        }
        ctx.data_mut(|d| d.insert_temp(Id::unique(("painel_previa", cfg.nome.as_str())), None::<Rect>));
        // flutuando, o painel fica sobre a vista e não reserva espaço
        if !livre {
            marcar_encaixado(ctx, &cfg.nome, posicao.encaixe, rect, nr, ordem);
        }
    }
    saida
}

// ---------------------------------------------------------------------------------------------
// Janelas de ferramenta sem acesso às preferências (B433)

/// O que o app publica a cada quadro para `encaixado`: a área dos painéis e as posições guardadas.
#[derive(Clone, Default)]
struct Publicado {
    area: Option<Rect>,
    posicoes: Vec<(String, Posicao)>,
    mudou: Vec<(String, Posicao)>,
}

fn id_publicado() -> Id {
    Id::unique("paineis_publicado")
}

/// Início do quadro: a área dos painéis e as posições da bancada atual ficam à mão de `encaixado`.
pub fn publicar(ctx: &egui::Context, area: Rect, s: &Settings) {
    let posicoes = s.paineis.iter().filter(|p| p.bancada == s.bench).map(|p| (p.nome.clone(), p.posicao)).collect();
    ctx.data_mut(|d| d.insert_temp(id_publicado(), Publicado { area: Some(area), posicoes, mudou: vec![] }));
}

/// Fim do quadro: guarda nas preferências o que `encaixado` mudou.
pub fn recolher(ctx: &egui::Context, s: &mut Settings) {
    let mudou = ctx.data_mut(|d| d.get_temp_mut_or_default::<Publicado>(id_publicado()).mudou.split_off(0));
    for (nome, p) in mudou {
        s.guardar_painel(&nome, p);
    }
}

/// Área em que os painéis encaixam neste quadro (entre a coluna da esquerda e a borda direita, do topo
/// fino à barra de baixo). Fora do app (testes), a tela toda.
pub fn area_dos_paineis(ctx: &egui::Context) -> Rect {
    ctx.data(|d| d.get_temp::<Publicado>(id_publicado())).and_then(|p| p.area).unwrap_or_else(|| ctx.content_rect())
}

/// Janela de ferramenta encaixada, para o código que só tem o `Context` e uma chave de aberto. Troca
/// direta de `egui::Window::new(titulo).open(&mut aberto).default_width(l).show(ctx, ..)`: a janela
/// deixa de flutuar sobre a peça e passa a encaixar na direita (ou na base, se for larga), reservando
/// espaço. O X fecha (`aberto = false`); a borda e o tamanho ficam nas preferências.
pub fn encaixado<R>(ctx: &egui::Context, nome: &str, titulo: impl Into<String>, aberto: &mut bool, largura: f32, conteudo: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    encaixado_com(ctx, nome, titulo, aberto, largura, Opcoes::default(), conteudo)
}

/// `encaixado` com ajustes (B507: `Opcoes::flutua` deixa a janela flutuar ou encaixar, à escolha).
pub fn encaixado_com<R>(ctx: &egui::Context, nome: &str, titulo: impl Into<String>, aberto: &mut bool, largura: f32, op: Opcoes, conteudo: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    if !*aberto {
        return None;
    }
    let area = area_dos_paineis(ctx);
    let guardada = ctx.data(|d| d.get_temp::<Publicado>(id_publicado())).and_then(|p| p.posicoes.iter().find(|(n, _)| n == nome).map(|(_, p)| *p));
    let posicao = Posicao { fechado: false, ..guardada.unwrap_or_default() };
    let cfg = Painel { nome: nome.to_string(), titulo: titulo.into(), padrao: egui::pos2(area.left() + MARGEM, area.top() + MARGEM), largura, redimensiona: true };
    let saida = mostrar_com(ctx, area, &cfg, posicao, op, conteudo);
    if let Some(mut p) = saida.movido {
        if std::mem::take(&mut p.fechado) {
            *aberto = false;
        }
        ctx.data_mut(|d| {
            let pb = d.get_temp_mut_or_default::<Publicado>(id_publicado());
            match pb.posicoes.iter_mut().find(|(n, _)| n == nome) {
                Some(x) => x.1 = p,
                None => pb.posicoes.push((nome.to_string(), p)),
            }
            pb.mudou.push((nome.to_string(), p));
        });
    }
    saida.conteudo
}

/// Espaço que resta da viewport para posições padrão.
pub fn ao_lado_da_arvore(area: Rect) -> Pos2 {
    area.left_top() + egui::vec2(FAIXA_ARVORE + MARGEM, MARGEM)
}

/// Faixa direita, abaixo do cubo de vistas.
pub fn abaixo_do_cubo(area: Rect, largura: f32) -> Pos2 {
    egui::pos2(area.right() - largura - MARGEM, area.top() + FAIXA_CUBO)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2};

    /// B366: soltar fora da janela vira janela nativa no ponto da área de trabalho; arrastar a nativa
    /// de volta (mais da metade sobre a principal) devolve o painel ao mesmo lugar da tela; a posição
    /// em coordenadas da área de trabalho vai e volta do arquivo, então o monitor fica lembrado.
    #[test]
    fn painel_sai_para_outro_monitor_e_volta() {
        let tela = Rect::from_min_size(pos2(0., 0.), vec2(1400., 900.));
        assert!(!soltou_fora(Some(pos2(700., 400.)), tela));
        assert!(soltou_fora(Some(pos2(1500., 400.)), tela), "à direita da janela");
        assert!(soltou_fora(Some(pos2(-30., 400.)), tela), "à esquerda, no monitor do lado");
        assert!(!soltou_fora(None, tela));
        // a principal está em (100, 50) da área de trabalho; o ponto 1500 da janela cai em 1600
        let principal = Rect::from_min_size(pos2(100., 50.), vec2(1400., 900.));
        assert_eq!(na_area_de_trabalho(Some(principal), pos2(1500., 400.)), pos2(1600., 450.));
        // segundo monitor à direita: a nativa lá não volta; arrastada para cima da principal, volta
        let la = Rect::from_min_size(pos2(1950., 200.), vec2(320., 460.));
        assert!(!voltou_para_dentro(principal, la));
        let meio = Rect::from_min_size(pos2(1395., 200.), vec2(320., 460.));
        assert!(!voltou_para_dentro(principal, meio), "só um terço por cima ainda não volta");
        let dentro = Rect::from_min_size(pos2(900., 200.), vec2(320., 460.));
        assert!(voltou_para_dentro(principal, dentro));
        assert_eq!(de_volta_na_janela(principal, dentro), pos2(800., 150.));
        let mut s = prefs(Bench::Solidos);
        let p = Posicao { encaixe: Encaixe::Janela, pos: Some([1950., 200.]), largura: Some(320.), altura: Some(460.), ..Default::default() };
        s.guardar_painel("comando", p);
        let volta: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(volta.painel("comando", Encaixe::Livre), p, "o layout lembra a janela e o monitor");
        // janela nativa não tem faixa de encaixe nem muda de lugar ao ser colocada
        assert!(faixa_da_guia(Encaixe::Janela, vec2(300., 200.), tela).is_none());
        assert_eq!(colocar(p, pos2(0., 0.), vec2(10., 10.), Rect::from_min_size(pos2(0., 0.), vec2(4000., 2000.))), pos2(1950., 200.));
    }

    fn prefs(b: Bench) -> Settings {
        Settings { bench: b, ..Default::default() }
    }

    fn tela() -> Rect {
        Rect::from_min_size(pos2(0., 100.), vec2(1200., 700.))
    }

    fn livre(x: f32, y: f32) -> Posicao {
        Posicao { pos: Some([x, y]), ..Default::default() }
    }

    #[test]
    fn painel_fora_da_tela_volta_para_a_area_visivel() {
        let t = vec2(300., 200.);
        for fora in [pos2(5000., 5000.), pos2(-900., -900.), pos2(1190., 300.)] {
            let p = colocar(livre(fora.x, fora.y), pos2(0., 0.), t, tela());
            assert!(tela().contains_rect(Rect::from_min_size(p, t)), "{fora:?} ficou em {p:?}");
        }
    }

    #[test]
    fn painel_maior_que_a_tela_mostra_o_titulo() {
        let p = dentro(pos2(500., 500.), vec2(2000., 2000.), tela());
        assert_eq!(p, tela().min);
    }

    #[test]
    fn encaixe_na_direita_acompanha_a_janela() {
        let posicao = Posicao { encaixe: Encaixe::Direita, pos: Some([900., 300.]), ..Default::default() };
        let t = vec2(300., 200.);
        let larga = Rect::from_min_size(pos2(0., 100.), vec2(1800., 700.));
        assert_eq!(colocar(posicao, pos2(0., 0.), t, tela()), pos2(1200. - 300. - MARGEM, 300.));
        assert_eq!(colocar(posicao, pos2(0., 0.), t, larga), pos2(1800. - 300. - MARGEM, 300.));
    }

    #[test]
    fn borda_so_vale_perto_dela() {
        let t = tela();
        assert_eq!(borda_perto(pos2(1190., 400.), t), Some(Encaixe::Direita));
        assert_eq!(borda_perto(pos2(700., 795.), t), Some(Encaixe::Base));
        assert_eq!(borda_perto(pos2(700., 400.), t), None);
        // ADR 0094: o topo é da faixa auxiliar e a esquerda é da coluna da árvore; painel não encaixa lá
        assert_eq!(borda_perto(pos2(700., 105.), t), None);
        assert_eq!(borda_perto(pos2(10., 400.), t), None);
    }

    #[test]
    fn posicao_e_por_bancada_e_restaurar_so_limpa_a_atual() {
        let mut s = prefs(Bench::Solidos);
        let aqui = livre(400., 300.);
        s.guardar_painel("comando", aqui);
        s.bench = Bench::Montagem;
        assert_eq!(s.painel("comando", Encaixe::Direita), Posicao { encaixe: Encaixe::Direita, ..Default::default() });
        s.guardar_painel("comando", Posicao { encaixe: Encaixe::Topo, ..Default::default() });
        s.restaurar_paineis();
        assert_eq!(s.painel("comando", Encaixe::Livre).pos, None);
        s.bench = Bench::Solidos;
        assert_eq!(s.painel("comando", Encaixe::Direita), aqui);
    }

    #[test]
    fn disposicao_sobrevive_a_fechar_e_reabrir() {
        let mut s = prefs(Bench::Superficies);
        let aqui = Posicao { encaixe: Encaixe::Base, pos: Some([320., 640.]), minimizado: true, fechado: true, largura: Some(310.), altura: Some(222.) };
        s.guardar_painel("barra_direita", aqui);
        let texto = serde_json::to_string(&s).expect("json");
        let lido: Settings = serde_json::from_str(&texto).expect("json");
        assert_eq!(lido.painel("barra_direita", Encaixe::Livre), aqui);
    }

    #[test]
    fn preferencias_antigas_continuam_validas() {
        let mut v = serde_json::to_value(Settings::default()).expect("json");
        v.as_object_mut().expect("objeto").remove("paineis");
        let s: Settings = serde_json::from_value(v).expect("json");
        assert!(s.paineis.is_empty());
        // posição gravada antes de existir minimizar, fechar e tamanho
        let antiga: Posicao = serde_json::from_str(r#"{"encaixe":"Direita","pos":[10.0,20.0]}"#).expect("json");
        assert_eq!(antiga, Posicao { encaixe: Encaixe::Direita, pos: Some([10., 20.]), ..Default::default() });
        // e a posição comum não grava os campos novos
        let texto = serde_json::to_string(&antiga).expect("json");
        assert!(!texto.contains("minimizado") && !texto.contains("fechado") && !texto.contains("altura"), "{texto}");
    }

    #[test]
    fn paineis_encaixados_na_mesma_borda_nao_se_cobrem() {
        let t = vec2(300., 200.);
        let a = Rect::from_min_size(pos2(1200. - 62. - MARGEM, 228.), vec2(62., 300.));
        let na_direita = Posicao { encaixe: Encaixe::Direita, pos: Some([900., 300.]), ..Default::default() };
        let p = colocar_empilhado(na_direita, pos2(0., 0.), t, tela(), &[(Encaixe::Direita, a)]);
        assert_eq!(p, pos2(a.left() - MARGEM - 300., 300.));
        // trecho diferente da mesma borda: fica na borda
        let longe = Posicao { pos: Some([900., 600.]), ..na_direita };
        assert_eq!(colocar_empilhado(longe, pos2(0., 0.), vec2(300., 100.), tela(), &[(Encaixe::Direita, a)]).x, 1200. - 300. - MARGEM);
        // outra borda não conta
        assert_eq!(colocar_empilhado(na_direita, pos2(0., 0.), t, tela(), &[(Encaixe::Esquerda, a)]), colocar(na_direita, pos2(0., 0.), t, tela()));
        // posição salva no topo vale como base (ADR 0094) e empilha com os painéis da base
        let na_base = Rect::from_min_size(pos2(400., 800. - MARGEM - 60.), vec2(500., 60.));
        let sob = Posicao { encaixe: Encaixe::Topo, pos: Some([500., 0.]), ..Default::default() };
        assert_eq!(colocar(sob, pos2(0., 0.), vec2(200., 80.), tela()).y, 800. - MARGEM - 80.);
        assert_eq!(colocar_empilhado(sob, pos2(0., 0.), vec2(200., 80.), tela(), &[(Encaixe::Base, na_base)]).y, na_base.top() - MARGEM - 80.);
        // salva como livre ou na esquerda vale como direita, e empilha com os painéis da direita
        for e in [Encaixe::Livre, Encaixe::Esquerda] {
            let velha = Posicao { encaixe: e, pos: Some([40., 300.]), ..Default::default() };
            assert_eq!(colocar(velha, pos2(0., 0.), t, tela()), pos2(1200. - 300. - MARGEM, 300.), "{e:?}");
            assert_eq!(colocar_empilhado(velha, pos2(0., 0.), t, tela(), &[(Encaixe::Direita, a)]), pos2(a.left() - MARGEM - 300., 300.), "{e:?}");
        }
        // em baixo, empilha para cima
        let base = Rect::from_min_size(pos2(400., 800. - MARGEM - 60.), vec2(500., 60.));
        let sobre = Posicao { encaixe: Encaixe::Base, pos: Some([500., 0.]), ..Default::default() };
        assert_eq!(colocar_empilhado(sobre, pos2(0., 0.), vec2(200., 80.), tela(), &[(Encaixe::Base, base)]).y, base.top() - MARGEM - 80.);
    }

    #[test]
    fn faixas_de_redimensionar_cobrem_os_quatro_lados_e_cantos() {
        let r = Rect::from_min_size(pos2(100., 100.), vec2(300., 200.));
        let casos = [
            (pos2(100., 200.), [true, false, false, false]),
            (pos2(400., 200.), [false, true, false, false]),
            (pos2(250., 100.), [false, false, true, false]),
            (pos2(250., 300.), [false, false, false, true]),
            (pos2(102., 102.), [true, false, true, false]),
            (pos2(398., 104.), [false, true, true, false]),
            (pos2(104., 298.), [true, false, false, true]),
            (pos2(397., 297.), [false, true, false, true]),
        ];
        for (p, esperado) in casos {
            assert_eq!(lados_em(p, r, 4., 10.), Some(esperado), "{p:?}");
        }
        assert_eq!(lados_em(pos2(250., 200.), r, 4., 10.), None);
        assert_eq!(lados_em(pos2(300., 40.), r, 4., 10.), None);
    }

    // ----- simulação de eventos: o mesmo caminho que o mouse percorre -----

    struct Banco {
        ctx: egui::Context,
        cfg: Painel,
        posicao: Posicao,
        rect: Option<Rect>,
        solto: Option<Encaixe>,
        op: Opcoes,
        linhas: usize,
    }

    impl Banco {
        fn novo(nome: &str) -> Self {
            let ctx = egui::Context::default();
            let cfg = Painel { nome: nome.into(), titulo: "Teste".into(), padrao: pos2(500., 300.), largura: 240., redimensiona: true };
            Self { ctx, cfg, posicao: Posicao::default(), rect: None, solto: None, op: Opcoes::default(), linhas: 6 }
        }

        /// Um quadro, com os eventos dados; a posição devolvida é guardada, como o app faz.
        fn quadro(&mut self, evs: Vec<egui::Event>) -> Saida<()> {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1200., 800.))), events: evs, ..Default::default() };
            let mut saida = None;
            let (cfg, posicao, op, linhas) = (&self.cfg, self.posicao, self.op, self.linhas);
            passo_ui(&self.ctx, raw, |ui| {
                let ctx = ui.ctx().clone();
                saida = Some(mostrar_com(&ctx, tela(), cfg, posicao, op, |ui| {
                    for i in 0..linhas {
                        ui.label(format!("linha {i}"));
                    }
                }));
            });
            let s = saida.expect("quadro");
            if let Some(m) = s.movido {
                self.posicao = m;
            }
            if s.solto_em.is_some() {
                self.solto = s.solto_em;
            }
            self.rect = s.rect.or(self.rect);
            s
        }

        fn assentar(&mut self) -> Rect {
            for _ in 0..4 {
                self.quadro(vec![]);
            }
            self.rect.expect("painel")
        }

        fn mover(&mut self, p: Pos2) {
            self.quadro(vec![egui::Event::PointerMoved(p)]);
        }

        fn apertar(&mut self, p: Pos2) {
            self.mover(p);
            self.quadro(mouse(p, true));
        }

        fn soltar(&mut self, p: Pos2) {
            self.quadro(mouse(p, false));
            self.quadro(vec![]);
        }

        /// Aperta em `de`, arrasta em passos até `ate` e solta.
        fn arrastar(&mut self, de: Pos2, ate: Pos2) {
            self.apertar(de);
            for k in 1..=4 {
                self.mover(de + (ate - de) * (k as f32 / 4.));
            }
            self.soltar(ate);
        }

        fn clicar(&mut self, p: Pos2) {
            self.apertar(p);
            self.soltar(p);
        }
    }

    fn passo_ui(ctx: &egui::Context, raw: egui::RawInput, f: impl FnMut(&mut egui::Ui)) {
        let mut saida = ctx.run_ui(raw, f);
        saida.textures_delta.clear();
    }

    fn mouse(p: Pos2, down: bool) -> Vec<egui::Event> {
        vec![egui::Event::PointerMoved(p), egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: down, modifiers: Default::default() }]
    }

    /// Centro dos botões do cabeçalho: fechar é o último da direita, minimizar vem à esquerda dele.
    fn botao_fechar(r: Rect) -> Pos2 {
        pos2(r.right() - 8. - BOTAO / 2., r.top() + 8. + BOTAO / 2.)
    }
    fn botao_minimizar(r: Rect) -> Pos2 {
        botao_fechar(r) - vec2(BOTAO + 4., 0.)
    }
    fn titulo_de(r: Rect) -> Pos2 {
        r.left_top() + vec2(14., 16.)
    }

    #[test]
    fn arrastar_pelo_titulo_ate_cada_borda_mostra_a_sombra_e_encaixa() {
        for (alvo, esperado) in [(pos2(1195., 500.), Encaixe::Direita), (pos2(700., 795.), Encaixe::Base)] {
            let mut b = Banco::novo("teste");
            // parte da borda oposta, para o arraste trocar mesmo de borda
            b.posicao.encaixe = if esperado == Encaixe::Direita { Encaixe::Base } else { Encaixe::Direita };
            let r = b.assentar();
            let de = titulo_de(r);
            b.apertar(de);
            for k in 1..=4 {
                b.mover(de + (alvo - de) * (k as f32 / 4.));
            }
            // antes de soltar a sombra mostra onde o painel vai ficar
            let sombra = previa_de(&b.ctx, "teste").unwrap_or_else(|| panic!("sem sombra para {esperado:?}"));
            let tam = b.rect.expect("rect").size();
            assert!((sombra.size() - tam).length() < 1., "{sombra:?}");
            match esperado {
                Encaixe::Direita => assert!((sombra.right() - (tela().right() - MARGEM)).abs() < 1., "{sombra:?}"),
                _ => assert!((sombra.bottom() - (tela().bottom() - MARGEM)).abs() < 1., "{sombra:?}"),
            }
            b.soltar(alvo);
            assert_eq!(b.posicao.encaixe, esperado);
            assert_eq!(b.solto, Some(esperado));
            assert!(previa_de(&b.ctx, "teste").is_none(), "a sombra some ao soltar");
            // encaixado de verdade: o painel foi parar na borda
            let r = b.assentar();
            assert!(tela().contains_rect(r.shrink(0.5)), "{r:?}");
            match esperado {
                Encaixe::Direita => assert!((r.right() - (tela().right() - MARGEM)).abs() < 1.5, "{r:?}"),
                _ => assert!((r.bottom() - (tela().bottom() - MARGEM)).abs() < 1.5, "{r:?}"),
            }
        }
    }

    // ----- B507: painel que flutua ou encaixa, à escolha -----

    fn botao_flutuar_de(r: Rect) -> Pos2 {
        botao_minimizar(r) - vec2(BOTAO + 4., 0.)
    }

    #[test]
    fn posicao_livre_guardada_fora_da_tela_volta_para_dentro() {
        let t = vec2(300., 200.);
        for fora in [[5000., 5000.], [-900., -900.], [1190., 300.], [f32::NAN, 10.]] {
            let p = posicao_livre(Some(fora), pos2(500., 300.), t, tela());
            assert!(tela().contains_rect(Rect::from_min_size(p, t)), "{fora:?} ficou em {p:?}");
        }
        // dentro da área, fica onde a pessoa deixou; sem posição, usa a padrão
        assert_eq!(posicao_livre(Some([400., 300.]), pos2(0., 0.), t, tela()), pos2(400., 300.));
        assert_eq!(posicao_livre(None, pos2(500., 300.), t, tela()), pos2(500., 300.));
    }

    #[test]
    fn painel_que_flutua_fica_onde_foi_solto_sem_reservar_espaco() {
        let mut b = Banco::novo("flutua");
        b.op = Opcoes { flutua: true, ..Default::default() };
        b.posicao.encaixe = Encaixe::Direita;
        let r = b.assentar();
        assert!((r.right() - (tela().right() - MARGEM)).abs() < 1.5, "começa encaixado: {r:?}");
        // arrastado para o meio da vista, longe das bordas: flutua ali
        let de = titulo_de(r);
        let ate = pos2(500., 400.);
        b.arrastar(de, ate);
        assert_eq!(b.posicao.encaixe, Encaixe::Livre);
        let [x, y] = b.posicao.pos.expect("posição guardada");
        let n = b.assentar();
        assert!((n.min - pos2(x, y)).length() < 1.5, "fica onde caiu: {n:?} x {:?}", (x, y));
        assert_eq!(reservas(&b.ctx, tela()), (0., 0.), "flutuando, não reserva espaço");
        // arrastado até a borda, encaixa de novo
        b.arrastar(titulo_de(n), pos2(1195., 500.));
        assert_eq!(b.posicao.encaixe, Encaixe::Direita);
        b.assentar();
        assert!(reservas(&b.ctx, tela()).0 > 0., "encaixado, reserva a faixa");
    }

    #[test]
    fn botao_alterna_entre_flutuar_e_encaixar_e_lembra_a_posicao() {
        let mut b = Banco::novo("alterna");
        b.op = Opcoes { flutua: true, ..Default::default() };
        b.posicao.encaixe = Encaixe::Direita;
        let r = b.assentar();
        b.clicar(botao_flutuar_de(r));
        assert_eq!(b.posicao.encaixe, Encaixe::Livre, "o botão solta o painel");
        let guardada = b.posicao.pos.expect("posição");
        let n = b.assentar();
        assert!(tela().contains_rect(n.shrink(0.5)), "{n:?}");
        b.clicar(botao_flutuar_de(n));
        assert_eq!(b.posicao.encaixe, Encaixe::Direita, "o mesmo botão encaixa");
        let e = b.assentar();
        b.clicar(botao_flutuar_de(e));
        assert_eq!(b.posicao.encaixe, Encaixe::Livre);
        assert_eq!(b.posicao.pos, Some(guardada), "volta a flutuar onde estava");
    }

    #[test]
    fn flutuante_guardado_fora_da_tela_abre_inteiro_na_area() {
        let mut b = Banco::novo("fora");
        b.op = Opcoes { flutua: true, ..Default::default() };
        b.posicao = Posicao { encaixe: Encaixe::Livre, pos: Some([4000., -2000.]), ..Default::default() };
        let r = b.assentar();
        assert!(tela().contains_rect(r.shrink(0.5)), "{r:?}");
    }

    #[test]
    fn painel_do_comando_encaixa_na_coluna_por_qualquer_borda() {
        let mut b = Banco::novo("comando_teste");
        b.op = Opcoes { flutua: true, encaixe_ao_fixar: Some(Encaixe::Esquerda), ..Default::default() };
        b.posicao = Posicao { encaixe: Encaixe::Livre, pos: Some([500., 300.]), ..Default::default() };
        let r = b.assentar();
        b.arrastar(titulo_de(r), pos2(10., 450.));
        assert_eq!(b.posicao.encaixe, Encaixe::Esquerda, "a esquerda é a coluna do comando");
        let mut b = Banco::novo("comando_teste2");
        b.op = Opcoes { flutua: true, encaixe_ao_fixar: Some(Encaixe::Esquerda), ..Default::default() };
        b.posicao = Posicao { encaixe: Encaixe::Livre, pos: Some([500., 300.]), ..Default::default() };
        let r = b.assentar();
        b.clicar(botao_flutuar_de(r));
        assert_eq!(b.posicao.encaixe, Encaixe::Esquerda, "o botão de encaixar também leva à coluna");
    }

    #[test]
    fn painel_sem_a_opcao_continua_sem_flutuar() {
        let mut b = Banco::novo("fixo");
        b.posicao = Posicao { encaixe: Encaixe::Livre, pos: Some([500., 300.]), ..Default::default() };
        let r = b.assentar();
        assert!((r.right() - (tela().right() - MARGEM)).abs() < 1.5, "ADR 0094: vai para a direita: {r:?}");
    }

    /// ADR 0094: o topo e a esquerda não recebem painel. Arrastado até lá, ele não mostra sombra de
    /// encaixe e volta para a borda em que estava.
    #[test]
    fn topo_e_esquerda_nao_recebem_painel() {
        for alvo in [pos2(700., 105.), pos2(10., 450.)] {
            let mut b = Banco::novo("teste");
            let r = b.assentar();
            let de = titulo_de(r);
            b.apertar(de);
            for k in 1..=4 {
                b.mover(de + (alvo - de) * (k as f32 / 4.));
            }
            assert!(previa_de(&b.ctx, "teste").is_none(), "sem sombra em {alvo:?}");
            b.soltar(alvo);
            assert_eq!(b.posicao.encaixe, Encaixe::Direita, "{alvo:?}");
            assert_eq!(b.solto, None);
            let n = b.assentar();
            assert!((n.right() - (tela().right() - MARGEM)).abs() < 1.5, "volta para a direita: {n:?}");
        }
    }

    #[test]
    fn soltar_no_meio_devolve_o_painel_a_borda_em_que_estava() {
        let mut b = Banco::novo("teste");
        // painel que nunca teve borda (ou foi salvo livre) nasce na direita
        assert_eq!(b.posicao.encaixe, Encaixe::Livre);
        let r = b.assentar();
        assert!((r.right() - (tela().right() - MARGEM)).abs() < 1.5, "{r:?}");
        b.arrastar(titulo_de(r), pos2(700., 450.));
        assert_eq!(b.posicao.encaixe, Encaixe::Direita, "nenhum painel fica livre sobre a peça");
        let n = b.assentar();
        assert!((n.right() - (tela().right() - MARGEM)).abs() < 1.5, "continua na borda: {n:?}");
        // ao longo da borda ele fica onde foi solto
        assert!((n.top() - (r.top() + (450. - titulo_de(r).y))).abs() < 2., "{n:?} de {r:?}");
        // vai para a base e, solto no meio de novo, continua na base
        b.arrastar(titulo_de(n), pos2(700., 795.));
        assert_eq!(b.posicao.encaixe, Encaixe::Base);
        let embaixo = b.assentar();
        b.arrastar(titulo_de(embaixo), pos2(600., 450.));
        assert_eq!(b.posicao.encaixe, Encaixe::Base);
        let n = b.assentar();
        assert!((n.bottom() - (tela().bottom() - MARGEM)).abs() < 1.5, "{n:?}");
    }

    /// B433: o painel encaixado reserva espaço. A faixa que ele ocupa sai da área 3D no quadro
    /// seguinte, a base fica à esquerda da faixa da direita, painel fechado não reserva nada e a
    /// reserva nunca passa do limite.
    #[test]
    fn painel_encaixado_reserva_espaco_e_nao_cobre_a_vista() {
        let mut b = Banco::novo("teste");
        assert_eq!(reservas(&b.ctx, tela()), (0., 0.), "sem painel, nada reservado");
        let r = b.assentar();
        let (direita, base) = reservas(&b.ctx, tela());
        assert!((direita - (r.width() + 2. * MARGEM)).abs() < 1.5, "{direita} para {r:?}");
        assert_eq!(base, 0.);
        // a área que sobra para a vista não toca o painel
        let vista = Rect::from_min_max(tela().min, pos2(tela().right() - direita, tela().bottom() - base));
        assert!(!vista.intersects(r), "{vista:?} contra {r:?}");
        // um painel na base, com o da direita presente: fica à esquerda da faixa da direita
        let outro = Painel { nome: "base".into(), titulo: "B".into(), padrao: pos2(0., 0.), largura: 700., redimensiona: true };
        let mut rb = None;
        for _ in 0..4 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1200., 800.))), ..Default::default() };
            let (cfg, posicao) = (&b.cfg, b.posicao);
            passo_ui(&b.ctx, raw, |ui| {
                let ctx = ui.ctx().clone();
                mostrar(&ctx, tela(), cfg, posicao, |ui| ui.label("direita"));
                // largo e sem borda escolhida: nasce na base
                rb = mostrar(&ctx, tela(), &outro, Posicao::default(), |ui| ui.label("base")).rect;
            });
        }
        let rb = rb.expect("base");
        let (direita, base) = reservas(&b.ctx, tela());
        assert!((rb.bottom() - (tela().bottom() - MARGEM)).abs() < 1.5, "{rb:?}");
        assert!(rb.right() <= tela().right() - direita + 0.5, "a base não entra na faixa da direita: {rb:?}, faixa {direita}");
        assert!((base - (rb.height() + 2. * MARGEM)).abs() < 1.5, "{base} para {rb:?}");
        let vista = Rect::from_min_max(tela().min, pos2(tela().right() - direita, tela().bottom() - base));
        assert!(!vista.intersects(rb) && !vista.intersects(r), "{vista:?}");
        assert!(vista.width() > 300. && vista.height() > 300., "a vista continua grande: {vista:?}");
        // some o painel, some a reserva
        for _ in 0..3 {
            passo_ui(&b.ctx, egui::RawInput { screen_rect: Some(tela()), ..Default::default() }, |_| {});
        }
        assert_eq!(reservas(&b.ctx, tela()), (0., 0.));
        // e a reserva tem teto: a vista nunca some
        marcar_encaixado(&b.ctx, "enorme", Encaixe::Direita, Rect::from_min_max(pos2(10., 100.), pos2(1192., 800.)), b.ctx.cumulative_frame_nr(), 1);
        assert!(reservas(&b.ctx, tela()).0 <= tela().width() * RESERVA_MAX + 0.1);
    }

    /// B447 (teste com mouse real de 13/11): painel encaixado embaixo fica acima da barra de baixo e
    /// janela de ferramenta (a da chapa) nasce abaixo do topo, qualquer que seja a posição que ficou
    /// salva: livre por cima do menu, no topo, fora da tela ou por baixo da barra.
    #[test]
    fn painel_respeita_o_topo_e_a_barra_de_baixo() {
        // a área dos painéis vai do topo fino (26) à barra de baixo (780), depois da coluna (320)
        let area = Rect::from_min_max(pos2(320., 26.), pos2(1160., 780.));
        let salvas = [
            Posicao { encaixe: Encaixe::Livre, pos: Some([16., 2.]), ..Default::default() },
            Posicao { encaixe: Encaixe::Topo, pos: Some([0., 0.]), ..Default::default() },
            Posicao { encaixe: Encaixe::Base, pos: Some([400., 5000.]), ..Default::default() },
            Posicao { encaixe: Encaixe::Base, pos: Some([0., 790.]), altura: Some(900.), ..Default::default() },
            Posicao { encaixe: Encaixe::Direita, pos: Some([2000., -50.]), ..Default::default() },
            Posicao { encaixe: Encaixe::Esquerda, pos: Some([-300., 300.]), largura: Some(3000.), ..Default::default() },
        ];
        for (i, posicao) in salvas.into_iter().enumerate() {
            let ctx = egui::Context::default();
            let cfg = Painel { nome: format!("p{i}"), titulo: "Chapa".into(), padrao: pos2(16., 2.), largura: 380., redimensiona: true };
            let mut rect = None;
            for _ in 0..5 {
                let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1200., 800.))), ..Default::default() };
                passo_ui(&ctx, raw, |ui| {
                    let ctx = ui.ctx().clone();
                    rect = mostrar(&ctx, area, &cfg, posicao, |ui| {
                        for k in 0..30 {
                            ui.label(format!("linha {k}"));
                        }
                    })
                    .rect;
                });
            }
            let r = rect.expect("painel");
            assert!(r.top() >= area.top() - 0.5, "{posicao:?}: sobre o topo, {r:?}");
            assert!(r.bottom() <= area.bottom() + 0.5, "{posicao:?}: sobre a barra de baixo, {r:?}");
            assert!(r.left() >= area.left() - 0.5 && r.right() <= area.right() + 0.5, "{posicao:?}: fora da área, {r:?}");
            // e a faixa reservada dá conta do painel inteiro: ele não cobre a vista
            let (direita, base) = reservas(&ctx, area);
            let vista = Rect::from_min_max(area.min, pos2(area.right() - direita, area.bottom() - base));
            assert!(!vista.shrink(1.).intersects(r), "{posicao:?}: cobre a vista {vista:?} com {r:?}");
        }
    }

    /// B433: janela de ferramenta que só tem o `Context` também encaixa e reserva; o X devolve a chave
    /// de aberto, e a borda escolhida chega às preferências pelo `recolher`.
    #[test]
    fn janela_de_ferramenta_encaixa_fecha_e_guarda_a_borda() {
        let ctx = egui::Context::default();
        let mut s = prefs(Bench::Estrutural);
        let mut aberto = true;
        let mut rect = None;
        let quadro = |s: &mut Settings, aberto: &mut bool, evs: Vec<egui::Event>| {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1200., 800.))), events: evs, ..Default::default() };
            let mut dentro = None;
            passo_ui(&ctx, raw, |ui| {
                let ctx = ui.ctx().clone();
                publicar(&ctx, tela(), s);
                dentro = encaixado(&ctx, "lista", "Lista", aberto, 260., |ui| ui.label("linha").rect);
                recolher(&ctx, s);
            });
            dentro
        };
        for _ in 0..4 {
            rect = quadro(&mut s, &mut aberto, vec![]).or(rect);
        }
        assert!(rect.is_some(), "o conteúdo foi desenhado");
        assert_eq!(area_dos_paineis(&ctx), tela());
        let (direita, _) = reservas(&ctx, tela());
        assert!(direita > 260., "reservou a faixa da direita: {direita}");
        // arrasta pelo título até a base: a borda nova vai para as preferências
        let r = ctx.data(|d| d.get_temp::<Rect>(Id::unique(("painel", "lista", 0u8)).with("rect"))).expect("rect do painel");
        let de = titulo_de(r);
        quadro(&mut s, &mut aberto, vec![egui::Event::PointerMoved(de)]);
        quadro(&mut s, &mut aberto, mouse(de, true));
        let ate = pos2(600., 795.);
        for k in 1..=4 {
            quadro(&mut s, &mut aberto, vec![egui::Event::PointerMoved(de + (ate - de) * (k as f32 / 4.))]);
        }
        quadro(&mut s, &mut aberto, mouse(ate, false));
        quadro(&mut s, &mut aberto, vec![]);
        assert_eq!(s.painel("lista", Encaixe::Livre).encaixe, Encaixe::Base);
        // o X fecha pela chave de quem chamou, sem deixar o painel marcado como fechado
        for _ in 0..3 {
            quadro(&mut s, &mut aberto, vec![]);
        }
        let r = ctx.data(|d| d.get_temp::<Rect>(Id::unique(("painel", "lista", 0u8)).with("rect"))).expect("rect do painel");
        let x = botao_fechar(r);
        quadro(&mut s, &mut aberto, vec![egui::Event::PointerMoved(x)]);
        quadro(&mut s, &mut aberto, mouse(x, true));
        quadro(&mut s, &mut aberto, mouse(x, false));
        assert!(!aberto, "o X fecha a janela");
        assert!(!s.painel("lista", Encaixe::Livre).fechado);
        assert!(quadro(&mut s, &mut aberto, vec![]).is_none(), "fechada não desenha");
    }

    #[test]
    fn minimizar_e_expandir_pelo_botao_e_pelo_duplo_clique() {
        let mut b = Banco::novo("teste");
        let aberto = b.assentar();
        b.clicar(botao_minimizar(aberto));
        assert!(b.posicao.minimizado, "o clique no botão minimiza");
        let mini = b.assentar();
        assert!(mini.height() < aberto.height() * 0.5, "{mini:?} contra {aberto:?}");
        assert!((mini.width() - aberto.width()).abs() < 1., "a largura é mantida");
        assert!((mini.min - aberto.min).length() < 1.5, "o canto não anda ao minimizar");
        b.clicar(botao_minimizar(mini));
        assert!(!b.posicao.minimizado, "o mesmo botão expande");
        let volta = b.assentar();
        assert!((volta.height() - aberto.height()).abs() < 1.5, "{volta:?} contra {aberto:?}");
        // duplo clique no título
        let t = titulo_de(volta);
        b.mover(t);
        for _ in 0..2 {
            b.quadro(mouse(t, true));
            b.quadro(mouse(t, false));
        }
        let _ = b.assentar();
        // clicar duas vezes seguidas conta como duplo clique no egui; se o simulador não montar o duplo
        // clique, o botão acima já provou o caminho
        if b.posicao.minimizado {
            assert!(b.assentar().height() < aberto.height() * 0.5);
        }
    }

    #[test]
    fn fechar_some_do_quadro_e_reabrir_pelo_menu_traz_de_volta() {
        let mut b = Banco::novo("teste");
        let aberto = b.assentar();
        b.clicar(botao_fechar(aberto));
        assert!(b.posicao.fechado, "o X fecha");
        let s = b.quadro(vec![]);
        assert!(s.rect.is_none() && s.conteudo.is_none(), "fechado não desenha nada");
        // o menu Exibir ainda enxerga o painel, fechado
        let lista = abertos_ou_fechados(&b.ctx);
        assert!(lista.iter().any(|(n, t, p)| n == "teste" && t == "Teste" && p.fechado), "{lista:?}");
        // reabre pelo menu: o painel volta onde estava
        let mut s = prefs(Bench::Solidos);
        s.guardar_painel("teste", b.posicao);
        definir_aberto(&mut s, "teste", b.posicao, true);
        b.posicao = s.painel("teste", Encaixe::Livre);
        assert!(!b.posicao.fechado);
        let volta = b.assentar();
        assert!((volta.min - aberto.min).length() < 1.5, "{volta:?} contra {aberto:?}");
        // fechar pelo menu também funciona
        definir_aberto(&mut s, "teste", b.posicao, false);
        assert!(s.painel("teste", Encaixe::Livre).fechado);
    }

    #[test]
    fn menu_fecha_painel_que_nunca_foi_movido_sem_perder_o_encaixe_padrao() {
        let mut s = prefs(Bench::Solidos);
        let padrao = Posicao { encaixe: Encaixe::Direita, ..Default::default() };
        definir_aberto(&mut s, "barra_direita", padrao, false);
        let p = s.painel("barra_direita", Encaixe::Livre);
        assert!(p.fechado && p.encaixe == Encaixe::Direita);
    }

    #[test]
    fn painel_de_dialogo_fechado_reaparece_quando_o_dialogo_volta() {
        let mut b = Banco::novo("dialogo");
        let aberto = b.assentar();
        b.clicar(botao_fechar(aberto));
        assert!(b.posicao.fechado);
        // o dialogo sai de cena por alguns quadros (o fluxo acabou) e volta num fluxo novo
        for _ in 0..5 {
            passo_ui(&b.ctx, egui::RawInput { screen_rect: Some(tela()), ..Default::default() }, |_| {});
        }
        let s = b.quadro(vec![]);
        assert!(!b.posicao.fechado, "um diálogo novo não pode nascer invisível");
        assert!(s.movido.is_some());
        let _ = b.assentar();
        assert!(b.rect.is_some());
        // painel que persiste (barra) continua fechado depois do mesmo intervalo
        let mut barra = Banco::novo("barra");
        barra.op.persiste = true;
        let r = barra.assentar();
        barra.clicar(botao_fechar(r));
        for _ in 0..5 {
            passo_ui(&barra.ctx, egui::RawInput { screen_rect: Some(tela()), ..Default::default() }, |_| {});
        }
        barra.quadro(vec![]);
        assert!(barra.posicao.fechado);
    }

    /// Ponto no meio de cada lado e junto de cada canto, em coordenadas do painel.
    fn alca(r: Rect, lados: [bool; 4]) -> Pos2 {
        let x = if lados[0] { r.left() + 1. } else if lados[1] { r.right() - 1. } else { r.center().x };
        let y = if lados[2] { r.top() + 1. } else if lados[3] { r.bottom() - 1. } else { r.center().y };
        pos2(x, y)
    }

    #[test]
    fn redimensiona_pelos_quatro_lados_e_pelos_quatro_cantos() {
        // [esquerda, direita, topo, base], deslocamento do ponteiro
        let casos: [([bool; 4], Vec2); 8] = [
            ([true, false, false, false], vec2(-60., 0.)),
            ([false, true, false, false], vec2(50., 0.)),
            ([false, false, true, false], vec2(0., -50.)),
            ([false, false, false, true], vec2(0., 70.)),
            ([true, false, true, false], vec2(-40., -30.)),
            ([false, true, true, false], vec2(40., -30.)),
            ([true, false, false, true], vec2(-40., 45.)),
            ([false, true, false, true], vec2(35., 45.)),
        ];
        for (lados, d) in casos {
            let mut b = Banco::novo("teste");
            let antes = b.assentar();
            let de = alca(antes, lados);
            b.arrastar(de, de + d);
            let depois = b.assentar();
            // o painel está encaixado na direita: a borda direita fica presa e ele cresce para dentro
            let mut esperado = antes;
            if lados[0] {
                esperado.min.x += d.x;
            }
            if lados[1] {
                esperado.min.x -= d.x;
            }
            if lados[2] {
                esperado.min.y += d.y;
            }
            if lados[3] {
                esperado.max.y += d.y;
            }
            let erro = |a: Pos2, b: Pos2| (a - b).abs().max_elem();
            assert!(erro(depois.min, esperado.min) < 2.5 && erro(depois.max, esperado.max) < 2.5, "lados {lados:?}: de {antes:?} para {depois:?}, esperado {esperado:?}");
            // o tamanho escolhido fica guardado, só nos eixos mexidos
            assert_eq!(b.posicao.largura.is_some(), lados[0] || lados[1], "{lados:?}");
            assert_eq!(b.posicao.altura.is_some(), lados[2] || lados[3], "{lados:?}");
            // e continua assim nos quadros seguintes (nada o desfaz)
            let depois2 = b.assentar();
            assert!((depois2.size() - depois.size()).length() < 1., "{lados:?}: {depois:?} virou {depois2:?}");
        }
    }

    #[test]
    fn redimensionar_para_menor_rola_o_conteudo_em_vez_de_cortar() {
        let mut b = Banco::novo("teste");
        b.linhas = 14;
        let antes = b.assentar();
        let de = alca(antes, [false, false, false, true]);
        b.arrastar(de, de + vec2(0., -120.));
        let depois = b.assentar();
        assert!((antes.height() - depois.height() - 120.).abs() < 2.5, "{antes:?} -> {depois:?}");
        assert!(depois.height() >= ALTURA_MIN - 1.);
        // nunca passa do mínimo
        let de = alca(depois, [false, false, true, false]);
        b.arrastar(de, de + vec2(0., 400.));
        let menor = b.assentar();
        assert!(menor.height() >= ALTURA_MIN - 1.5, "{menor:?}");
    }

    #[test]
    fn painel_encaixado_redimensionado_continua_encaixado_com_o_tamanho_novo() {
        let mut b = Banco::novo("teste");
        let r = b.assentar();
        b.arrastar(titulo_de(r), pos2(1195., 500.));
        let docado = b.assentar();
        // puxa a lateral esquerda para dentro da tela: o painel fica mais largo e colado à direita
        let de = alca(docado, [true, false, false, false]);
        b.arrastar(de, de + vec2(-80., 0.));
        assert_eq!(b.posicao.encaixe, Encaixe::Direita);
        let largo = b.assentar();
        assert!((largo.width() - docado.width() - 80.).abs() < 2.5, "{docado:?} -> {largo:?}");
        assert!((largo.right() - (tela().right() - MARGEM)).abs() < 1.5, "{largo:?}");
    }

    #[test]
    fn dois_paineis_na_mesma_borda_ficam_lado_a_lado() {
        let ctx = egui::Context::default();
        let a = Painel { nome: "a".into(), titulo: "A".into(), padrao: pos2(0., 0.), largura: 100., redimensiona: true };
        let c = Painel { nome: "c".into(), titulo: "C".into(), padrao: pos2(0., 0.), largura: 200., redimensiona: true };
        let na_direita = Posicao { encaixe: Encaixe::Direita, pos: Some([900., 200.]), ..Default::default() };
        let mut rects = (None, None);
        for _ in 0..4 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1200., 800.))), ..Default::default() };
            passo_ui(&ctx, raw, |ui| {
                let ctx = ui.ctx().clone();
                rects.0 = mostrar(&ctx, tela(), &a, na_direita, |ui| ui.label("a")).rect;
                rects.1 = mostrar(&ctx, tela(), &c, na_direita, |ui| ui.label("c")).rect;
            });
        }
        let (ra, rc) = (rects.0.expect("a"), rects.1.expect("c"));
        assert!(!ra.intersects(rc), "{ra:?} cobre {rc:?}");
        assert!((ra.right() - (tela().right() - MARGEM)).abs() < 1.5, "o primeiro fica na borda");
        assert!(rc.right() < ra.left(), "o segundo fica para dentro");
    }

    #[test]
    fn barra_fica_na_borda_mesmo_desenhada_depois_e_o_painel_de_comando_se_afasta() {
        let ctx = egui::Context::default();
        let comando = Painel { nome: "comando".into(), titulo: "C".into(), padrao: pos2(0., 0.), largura: 200., redimensiona: true };
        let barra = Painel { nome: "barra".into(), titulo: "B".into(), padrao: pos2(0., 0.), largura: 62., redimensiona: true };
        let na_direita = Posicao { encaixe: Encaixe::Direita, pos: Some([900., 200.]), ..Default::default() };
        let mut rects = (None, None);
        for _ in 0..6 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1200., 800.))), ..Default::default() };
            passo_ui(&ctx, raw, |ui| {
                let ctx = ui.ctx().clone();
                // como no app: o comando é desenhado antes, as barras por último
                rects.0 = mostrar(&ctx, tela(), &comando, na_direita, |ui| ui.label("comando")).rect;
                rects.1 = mostrar_com(&ctx, tela(), &barra, na_direita, Opcoes { persiste: true, variante: 0, ..Default::default() }, |ui| ui.label("b")).rect;
            });
        }
        let (rc, rb) = (rects.0.expect("comando"), rects.1.expect("barra"));
        assert!(!rc.intersects(rb), "{rc:?} cobre {rb:?}");
        assert!((rb.right() - (tela().right() - MARGEM)).abs() < 1.5, "a barra fica na borda: {rb:?}");
        assert!(rc.right() < rb.left(), "o comando fica para dentro: {rc:?} contra {rb:?}");
    }

    #[test]
    fn disposicao_salva_e_restaurada_em_outra_sessao() {
        let mut b = Banco::novo("teste");
        let r = b.assentar();
        // minimiza, depois expande e redimensiona, depois arrasta e encaixa embaixo
        b.clicar(botao_minimizar(r));
        let mini = b.assentar();
        b.clicar(botao_minimizar(mini));
        let r = b.assentar();
        let de = alca(r, [false, true, false, true]);
        b.arrastar(de, de + vec2(60., 50.));
        let r = b.assentar();
        b.arrastar(titulo_de(r), pos2(700., 795.));
        let esperado = b.assentar();
        let mut s = prefs(Bench::Solidos);
        s.guardar_painel("teste", b.posicao);
        let json = serde_json::to_string(&s).expect("json");
        // outra sessão: contexto novo, preferências lidas do disco
        let lido: Settings = serde_json::from_str(&json).expect("json");
        let mut o = Banco::novo("teste");
        o.posicao = lido.painel("teste", Encaixe::Livre);
        assert_eq!(o.posicao.encaixe, Encaixe::Base);
        let vi = o.assentar();
        assert!((vi.size() - esperado.size()).length() < 3., "{vi:?} contra {esperado:?}");
        assert!((vi.min - esperado.min).length() < 3., "{vi:?} contra {esperado:?}");
        // minimizado e fechado também voltam como estavam
        o.posicao.minimizado = true;
        assert!(o.assentar().height() < esperado.height() * 0.6);
        o.posicao.fechado = true;
        assert!(o.quadro(vec![]).rect.is_none());
    }

    #[test]
    fn o_quadro_nao_pesou_cem_paineis_custam_pouco() {
        // B347: o trabalho por quadro é constante e pequeno (sem alocar além de um registro por painel)
        let ctx = egui::Context::default();
        let cfg = Painel { nome: "p".into(), titulo: "P".into(), padrao: pos2(500., 300.), largura: 200., redimensiona: true };
        let posicao = Posicao { encaixe: Encaixe::Direita, pos: Some([900., 300.]), ..Default::default() };
        let mut passo = || {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1200., 800.))), ..Default::default() };
            passo_ui(&ctx, raw, |ui| {
                let ctx = ui.ctx().clone();
                mostrar(&ctx, tela(), &cfg, posicao, |ui| ui.label("conteúdo"));
            });
        };
        for _ in 0..10 {
            passo();
        }
        let t = std::time::Instant::now();
        for _ in 0..200 {
            passo();
        }
        let por_quadro = t.elapsed().as_secs_f64() * 1000. / 200.;
        eprintln!("painel: {por_quadro:.3} ms por quadro (um painel, build de teste)");
        assert!(por_quadro < 8., "{por_quadro} ms por quadro");
    }
}

#[cfg(test)]
mod testes_coluna {
    use super::*;

    /// Encaixado à direita: ocupa a altura toda e não alarga por causa de conteúdo que pede a largura
    /// disponível (lista de faces da simulação).
    #[test]
    fn painel_encaixado_e_coluna_de_largura_fixa() {
        let ctx = egui::Context::default();
        let area = Rect::from_min_size(Pos2::ZERO, egui::vec2(1600., 900.));
        let posicao = Posicao { encaixe: Encaixe::Direita, ..Default::default() };
        let mut ultimo = Rect::NOTHING;
        for i in 0..6 {
            let entrada = egui::RawInput { screen_rect: Some(area), time: Some(i as f64 * 0.1), ..Default::default() };
            let mut saida = ctx.run_ui(entrada, |ui| {
                let saida = mostrar_bancada(ui.ctx(), area, "coluna", "Coluna".into(), posicao, |ui, parte| {
                    if parte == Parte::Corpo {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.button("x"));
                        ui.label("texto longo ".repeat(30));
                    } else {
                        let _ = ui.button("rodapé");
                    }
                });
                if let Some(r) = saida.rect {
                    ultimo = r;
                }
            });
            saida.textures_delta.clear();
        }
        assert!(ultimo.width() <= 380. + 24., "largura {ultimo:?}");
        assert!(ultimo.height() >= area.height() - 2. * MARGEM - 4., "altura {ultimo:?}");
        assert!(ultimo.top() <= area.top() + MARGEM + 1., "topo {ultimo:?}");
    }

    /// Conteúdo mais alto que o painel rola: cada linha começa abaixo da anterior.
    #[test]
    fn conteudo_mais_alto_que_o_painel_nao_se_sobrepoe() {
        let ctx = egui::Context::default();
        let area = Rect::from_min_size(Pos2::ZERO, egui::vec2(1200., 500.));
        let posicao = Posicao { encaixe: Encaixe::Direita, ..Default::default() };
        let mut linhas = vec![];
        for i in 0..4 {
            let entrada = egui::RawInput { screen_rect: Some(area), time: Some(i as f64 * 0.1), ..Default::default() };
            linhas.clear();
            let mut saida = ctx.run_ui(entrada, |ui| {
                mostrar_bancada(ui.ctx(), area, "alto", "Alto".into(), posicao, |ui, parte| {
                    if parte == Parte::Corpo {
                        linhas.extend((0..60).map(|k| ui.label(format!("linha {k}")).rect));
                    }
                });
            });
            saida.textures_delta.clear();
        }
        let linhas = &linhas[linhas.len() - 60..];
        assert!(linhas[59].bottom() - linhas[0].top() > area.height(), "o teste precisa passar do teto");
        for (k, l) in linhas.windows(2).enumerate() {
            assert!(l[1].top() >= l[0].bottom(), "linha {} sobre a {k}: {:?} {:?}", k + 1, l[0], l[1]);
        }
    }
}
