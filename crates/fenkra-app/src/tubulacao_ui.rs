// SPDX-License-Identifier: LGPL-2.1-or-later
//! B127, B128, B138 e B574: comando "Tubulação e chicote". Um painel só, com uma aba por assunto: rota
//! de tubo por pontos, conexões, isométrico, chicote e molde da oficina. A conta mora no
//! `fenkra-solidos` (`rota_tubo`, `conexoes`, `isometrico`, `chicote`, `st_molde`); aqui ficam os campos,
//! a prévia no 3D e a gravação dos arquivos.
//!
//! O painel trabalha numa cópia. Só o botão de cada aba (ou o Concluir) leva a mudança à peça, num passo
//! de desfazer.

use crate::app::{fmt, App};
use crate::i18n::tr;
use crate::render::Camera;
use eframe::egui::{self, Align2, Color32, FontId, RichText, Stroke};
use fenkra_core::{Document, Id};
use fenkra_solidos::chicote::{chicotes, gravar, Chicote, Conector, Fio, No, Trecho};
use fenkra_solidos::conexoes::{de_por_traco, Conexao, Familia, Medida};
use fenkra_solidos::isometrico::{conexoes, gravar_conexoes, isometrico, ConexaoNaRota};
use fenkra_solidos::rota_tubo::{atualizar, criar, ler, rotas, ParamRota};
use fenkra_solidos::st_dobra_corte::{Camada, Desenho};
use fenkra_solidos::{st_dobra_saida, st_molde};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Aba {
    #[default]
    Rota,
    Conexoes,
    Isometrico,
    Chicote,
    Molde,
}

/// Estado do painel, guardado no contexto da interface enquanto o comando está aberto.
#[derive(Clone)]
struct Estado {
    aba: Aba,
    /// rota aberta (`None` = nova)
    rota_id: Option<Id>,
    rota: ParamRota,
    conexao: Conexao,
    ponto: usize,
    traco: u32,
    /// posição do chicote na lista da peça (`None` = novo)
    chicote_id: Option<usize>,
    chicote: Chicote,
    escala: f64,
    molde: usize,
    zoom: f32,
    /// desenho da aba e o que ele retrata: (aba, geração, texto do pedido)
    folha: Option<(FolhaChave, Arc<Result<Desenho, String>>)>,
    /// moldes da peça e avisos dos rasgos, por geração do recálculo
    moldes: Option<(u64, Arc<Moldes>)>,
}

type FolhaChave = (Aba, String);
type Moldes = (Vec<(String, Desenho)>, Vec<String>);

impl Default for Estado {
    fn default() -> Self {
        Estado {
            aba: Aba::Rota,
            rota_id: None,
            rota: ParamRota::default(),
            conexao: Conexao::nova(Familia::Luva, 25.),
            ponto: 0,
            traco: 8,
            chicote_id: None,
            chicote: Chicote::exemplo(),
            escala: 2.,
            molde: 0,
            zoom: 1.,
            folha: None,
            moldes: None,
        }
    }
}

fn id() -> egui::Id {
    egui::Id::unique("tubulacao_estado")
}

/// Peça de demonstração: a rota padrão com três conexões e um tubo com rasgo, e o chicote de exemplo.
pub fn exemplo() -> Document {
    use fenkra_core::{CornerMode, CurveRef, FeatureKind, FitOptions, FitSlot, PointRef, RefKind, SectionKind, StructMember};
    let mut d = Document::new("Tubulação");
    if let Ok(rota) = criar(&mut d, &ParamRota::default()) {
        let na = |ponto, f| ConexaoNaRota { rota, ponto, conexao: Conexao::nova(f, 25.) };
        let _ = gravar_conexoes(&mut d, &[na(0, Familia::Flange), na(1, Familia::Luva), na(3, Familia::Flange)]);
    }
    let mut barra = |a: [f64; 3], b: [f64; 3], diametro: &str, corner, fit| {
        let l = d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(a), b: PointRef::Fixed(b), start: "0".into(), end: "0".into() });
        d.add_feature(FeatureKind::StructMember(StructMember {
            paths: vec![CurveRef::Ref(l)],
            family: "Tubo redondo".into(),
            designation: format!("{diametro}x3"),
            kind: SectionKind::TuboRedondo,
            dims: vec![diametro.into(), "3".into()],
            anchor: 0,
            angle: "0".into(),
            off_x: "0".into(),
            off_y: "0".into(),
            ext1: "0".into(),
            ext2: "0".into(),
            corner,
            gap: "0".into(),
            joints: vec![],
            material: String::new(),
            mirror: false,
            tube_bend: None,
            fit,
        }));
    };
    barra([0., -200., 0.], [500., -200., 0.], "60", CornerMode::Nenhum, FitOptions::default());
    barra([350., -200., 200.], [250., -200., 0.], "40", CornerMode::Encaixe, FitOptions { slot: FitSlot::Externo, ..Default::default() });
    let _ = gravar(&mut d, &[Chicote::exemplo()]);
    for r in &mut d.references {
        r.visible = false;
    }
    d
}

/// Abre o comando com a primeira rota e o primeiro chicote da peça, se houver.
pub fn abrir(app: &mut App) {
    app.tubulacao_open = true;
}

fn inicial(doc: &Document) -> Estado {
    let mut e = Estado::default();
    if let Some((id, p)) = rotas(doc).into_iter().next() {
        e.conexao = Conexao::nova(Familia::Luva, p.diametro);
        e.rota_id = Some(id);
        e.rota = p;
    }
    if let Some(c) = chicotes(doc).into_iter().next() {
        e.chicote_id = Some(0);
        e.chicote = c;
    }
    // desenvolvimento: FENKRA_DEMO_TUBULACAO=<rota|conexoes|isometrico|chicote|molde> escolhe a aba
    e.aba = match std::env::var("FENKRA_DEMO_TUBULACAO").as_deref() {
        Ok("conexoes") => Aba::Conexoes,
        Ok("isometrico") => Aba::Isometrico,
        Ok("chicote") => Aba::Chicote,
        Ok("molde") => Aba::Molde,
        _ => Aba::Rota,
    };
    e
}

fn erro(ui: &mut egui::Ui, t: &str) {
    ui.label(RichText::new(format!("⚠ {}", tr(t))).color(crate::theme::st_err()));
}

fn aviso(ui: &mut egui::Ui, t: &str) {
    ui.label(RichText::new(format!("⚠ {}", crate::i18n::tr_msg(&t).to_string())).color(crate::theme::st_warn()).small());
}

fn numero(ui: &mut egui::Ui, v: &mut f64, min: f64, sufixo: &str, dica: &str) {
    let r = ui.add(crate::ui_ext::dv(v).speed(0.5).range(min..=1e5).suffix(sufixo).max_decimals(3).dica(tr(dica)));
    crate::ui_ext::wheel(ui, &r, v);
}

fn campo(ui: &mut egui::Ui, nome: &str, v: &mut f64, min: f64, sufixo: &str, dica: &str) {
    ui.label(tr(nome));
    numero(ui, v, min, sufixo, dica);
    ui.end_row();
}

fn texto(ui: &mut egui::Ui, v: &mut String, largura: f32, dica: &str) {
    ui.add(egui::TextEdit::singleline(v).desired_width(largura)).on_hover_text(tr(dica));
}

fn ponto3(ui: &mut egui::Ui, p: &mut [f64; 3], dica: &str) {
    for v in p.iter_mut() {
        numero(ui, v, -1e5, "", dica);
    }
}

/// Escolha entre as rotas da peça.
fn escolher_rota(ui: &mut egui::Ui, e: &mut Estado, lista: &[(Id, ParamRota)], com_nova: bool) {
    let atual = lista.iter().find(|(i, _)| Some(*i) == e.rota_id).map_or(tr("Nova rota").to_string(), |(_, p)| p.nome.clone());
    egui::ComboBox::from_id_salt("tubulacao_rota").selected_text(atual).show_ui(ui, |ui| {
        if com_nova && ui.selectable_label(e.rota_id.is_none(), tr("Nova rota")).clicked() {
            e.rota_id = None;
            e.rota = ParamRota::default();
        }
        for (i, p) in lista {
            if ui.selectable_label(e.rota_id == Some(*i), &p.nome).clicked() {
                e.rota_id = Some(*i);
                e.rota = p.clone();
                e.conexao.de = p.diametro;
                e.ponto = 0;
            }
        }
    });
}

fn aba_rota(ui: &mut egui::Ui, e: &mut Estado, lista: &[(Id, ParamRota)]) {
    ui.horizontal(|ui| {
        escolher_rota(ui, e, lista, true);
        texto(ui, &mut e.rota.nome, 150., "Nome da rota na árvore e nas folhas.");
    });
    egui::Grid::new("tubulacao_tubo").num_columns(2).show(ui, |ui| {
        campo(ui, "Diâmetro do tubo", &mut e.rota.diametro, 0., " mm", "Diâmetro externo do tubo.");
        campo(ui, "Parede", &mut e.rota.parede, 0., " mm", "Espessura da parede do tubo.");
        campo(ui, "Raio mínimo", &mut e.rota.raio_min, 0., " mm", "Menor raio de centro que a sua ferramenta faz. Zero não avisa: o programa não traz tabela.");
        campo(ui, "Reto mínimo", &mut e.rota.reto_min, 0., " mm", "Menor trecho reto que a sua dobradeira consegue prender. Zero não avisa.");
        ui.label(tr("Material"));
        texto(ui, &mut e.rota.material, 150., "Material do tubo. Vazio usa o da peça.");
        ui.end_row();
    });
    ui.label(RichText::new(tr("Pontos do eixo")).strong());
    let n = e.rota.pontos.len();
    let mut tirar = None;
    egui::ScrollArea::vertical().id_salt("tubulacao_pontos").max_height(200.).show(ui, |ui| {
        egui::Grid::new("tubulacao_pontos").num_columns(6).striped(true).show(ui, |ui| {
            for t in ["", "X", "Y", "Z", "Raio", ""] {
                ui.label(RichText::new(tr(t)).weak());
            }
            ui.end_row();
            for k in 0..n {
                ui.label(format!("P{}", k + 1));
                ponto3(ui, &mut e.rota.pontos[k], "Coordenada do ponto na peça, em mm. No meio da rota, é o cruzamento das duas retas, antes do raio.");
                if k > 0 && k + 1 < n {
                    numero(ui, &mut e.rota.raios[k - 1], 0., "", "Raio de centro desta dobra, em mm.");
                } else {
                    ui.label("");
                }
                if ui.add_enabled(n > 2, egui::Button::new("✕").small()).on_hover_text(tr("Apaga este ponto da rota.")).clicked() {
                    tirar = Some(k);
                }
                ui.end_row();
            }
        });
    });
    if let Some(k) = tirar {
        e.rota.pontos.remove(k);
        // a dobra que some é a do ponto; na ponta, a do vizinho que virou ponta
        if !e.rota.raios.is_empty() {
            let r = k.saturating_sub(1).min(e.rota.raios.len() - 1);
            e.rota.raios.remove(r);
        }
    }
    if ui.button(tr("＋ Ponto")).on_hover_text(tr("Acrescenta um ponto no fim da rota, virando para outro lado.")).clicked() {
        novo_ponto(&mut e.rota);
    }
    ui.separator();
    match e.rota.tabela() {
        Ok(t) => {
            ui.label(format!("{}: {} mm", tr("Comprimento desenvolvido"), fmt(t.desenvolvido())));
            egui::Grid::new("tubulacao_dobras").num_columns(5).striped(true).show(ui, |ui| {
                for c in ["Dobra", "Avanço", "Giro", "Ângulo", "Raio"] {
                    ui.label(RichText::new(tr(c)).weak());
                }
                ui.end_row();
                for (k, d) in t.dobras.iter().enumerate() {
                    ui.label((k + 1).to_string());
                    ui.label(fmt(t.retos[k]));
                    ui.label(format!("{}°", fmt(d.rotacao)));
                    ui.label(format!("{}°", fmt(d.angulo)));
                    ui.label(fmt(d.raio));
                    ui.end_row();
                }
                ui.label(tr("fim"));
                ui.label(fmt(t.retos.last().copied().unwrap_or(0.)));
                ui.end_row();
            });
            if let Ok(d) = e.rota.erro_da_volta() {
                ui.label(RichText::new(format!("{}: {} mm", tr("Pontos refeitos pela tabela, maior diferença"), fmt(d))).weak().small());
            }
            for a in e.rota.avisos() {
                aviso(ui, &a);
            }
        }
        Err(m) => erro(ui, &m),
    }
}

/// Ponto novo no fim, perpendicular ao último trecho (alinhado não seria dobra).
fn novo_ponto(p: &mut ParamRota) {
    let n = p.pontos.len();
    let (a, b) = (p.pontos[n - 2], p.pontos[n - 1]);
    let v = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    // o eixo menos alinhado com o último trecho
    let k = (0..3).min_by(|i, j| v[*i].abs().total_cmp(&v[*j].abs())).unwrap_or(2);
    let raio = p.raios.last().copied().unwrap_or(p.diametro * 2.);
    let mut q = b;
    q[k] += (4. * raio).max(100.);
    p.pontos.push(q);
    p.raios.push(raio);
}

fn dica_da_medida(m: Medida) -> &'static str {
    match m {
        Medida::De => "Diâmetro externo do tubo que entra na conexão.",
        Medida::De2 => "Diâmetro externo do tubo da outra saída.",
        Medida::Parede => "Espessura do material da conexão.",
        Medida::Folga => "Quanto o furo é maior que o tubo, no diâmetro.",
        Medida::Encaixe => "Quanto o tubo entra na conexão.",
        Medida::Batente => "Largura do anel que segura os dois tubos no meio da luva.",
        Medida::Raio => "Raio da linha de centro da curva.",
        Medida::Angulo => "Quanto a curva vira.",
        Medida::Centro => "Do cruzamento dos eixos até a ponta.",
        Medida::Reto => "Trecho reto em cada ponta da redução.",
        Medida::Cone => "Comprimento da parte cônica.",
        Medida::DiametroFlange => "Diâmetro externo do flange.",
        Medida::Espessura => "Espessura do flange.",
        Medida::Furos => "Quantos furos de parafuso.",
        Medida::DiametroFuro => "Diâmetro de cada furo de parafuso.",
        Medida::CirculoFuros => "Diâmetro do círculo que passa pelo centro dos furos.",
    }
}

/// O que as abas pedem para fazer fora do painel.
enum Pedido {
    PecaDaConexao,
    PorNaRota,
    Tirar(usize),
    Salvar { nome: String, tipo: Tipo },
    TodosOsMoldes,
    LerFios,
    GravarFios,
}

#[derive(Clone, Copy)]
enum Tipo {
    Pdf,
    Dxf,
    Svg,
}

fn aba_conexoes(ui: &mut egui::Ui, e: &mut Estado, doc: &Document, lista: &[(Id, ParamRota)]) -> Option<Pedido> {
    let mut pedido = None;
    ui.horizontal_wrapped(|ui| {
        for f in Familia::TODAS {
            if ui.selectable_label(e.conexao.familia == f, tr(f.nome())).clicked() {
                let (norma, fonte) = (std::mem::take(&mut e.conexao.norma), std::mem::take(&mut e.conexao.fonte));
                e.conexao = Conexao { norma, fonte, ..Conexao::nova(f, e.conexao.de) };
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label(tr("Número de traço"));
        let r = ui.add(crate::ui_ext::dv(&mut e.traco).speed(0.1).range(1..=64).dica(tr("Diâmetro externo do tubo em dezesseis avos de polegada: traço 8 é 1/2 pol, 12,7 mm. Só o diâmetro; rosca e cone de 37° não são gerados.")));
        crate::ui_ext::wheel(ui, &r, &mut e.traco);
        if ui.button(tr("Usar")).on_hover_text(tr("Troca o diâmetro do tubo pelo do número de traço e refaz as proporções.")).clicked() {
            let (norma, fonte) = (std::mem::take(&mut e.conexao.norma), std::mem::take(&mut e.conexao.fonte));
            e.conexao = Conexao { norma, fonte, ..Conexao::nova(e.conexao.familia, de_por_traco(e.traco)) };
        }
    });
    egui::Grid::new("tubulacao_conexao").num_columns(2).show(ui, |ui| {
        for m in e.conexao.familia.medidas() {
            let mut v = e.conexao.medida(*m);
            campo(ui, m.nome(), &mut v, 0., m.unidade(), dica_da_medida(*m));
            if v != e.conexao.medida(*m) {
                e.conexao.definir(*m, v);
            }
        }
        ui.label(tr("Norma ou catálogo"));
        texto(ui, &mut e.conexao.norma, 170., "De onde saíram as medidas. Vazio: a lista de material não cita norma.");
        ui.end_row();
        ui.label(tr("Fonte"));
        texto(ui, &mut e.conexao.fonte, 170., "Edição, página ou endereço em que você conferiu. Sem a fonte, a lista marca a norma como sugestão.");
        ui.end_row();
    });
    ui.label(RichText::new(tr("As medidas de partida são sugestão do programa, não são de norma. Confira com o fabricante.")).weak().small());
    let valida = e.conexao.validar();
    if let Err(m) = &valida {
        erro(ui, m);
    }
    if ui.add_enabled(valida.is_ok(), egui::Button::new(tr("Salvar como peça…"))).on_hover_text(tr("Grava a conexão num arquivo de peça com as medidas como parâmetros, para inserir na montagem.")).clicked() {
        pedido = Some(Pedido::PecaDaConexao);
    }
    ui.separator();
    if lista.is_empty() {
        ui.label(RichText::new(tr("Crie uma rota na primeira aba para pôr conexões nela.")).weak());
        return pedido;
    }
    ui.horizontal(|ui| {
        escolher_rota(ui, e, lista, false);
        let n = lista.iter().find(|(i, _)| Some(*i) == e.rota_id).map_or(1, |(_, p)| p.pontos.len());
        let mut p = e.ponto.min(n - 1) + 1;
        ui.label(tr("Ponto"));
        let r = ui.add(crate::ui_ext::dv(&mut p).speed(0.1).range(1..=n).dica(tr("Ponto da rota que recebe a conexão: 1 é a primeira ponta.")));
        crate::ui_ext::wheel(ui, &r, &mut p);
        e.ponto = p.clamp(1, n) - 1;
        if ui.add_enabled(valida.is_ok() && e.rota_id.is_some(), egui::Button::new(tr("Pôr na rota"))).on_hover_text(tr("A conexão entra na lista de material e no isométrico. No 3D ela não é desenhada: insira a peça na montagem.")).clicked() {
            pedido = Some(Pedido::PorNaRota);
        }
    });
    for (k, c) in conexoes(doc).iter().enumerate().filter(|(_, c)| Some(c.rota) == e.rota_id) {
        ui.horizontal(|ui| {
            if ui.small_button("✕").on_hover_text(tr("Tira esta conexão da rota.")).clicked() {
                pedido = Some(Pedido::Tirar(k));
            }
            ui.label(format!("P{} · {}", c.ponto + 1, c.conexao.descricao()));
        });
    }
    pedido
}

/// Botões de gravação de uma folha.
fn botoes_da_folha(ui: &mut egui::Ui, nome: &str) -> Option<Pedido> {
    let mut out = None;
    ui.horizontal(|ui| {
        for (t, tipo, dica) in [
            ("PDF…", Tipo::Pdf, "Folhas A4 em tamanho real, com marcas de emenda. Imprima em 100 %, sem ajustar à página."),
            ("DXF…", Tipo::Dxf, "Desenho em milímetros para corte ou traçagem."),
            ("SVG…", Tipo::Svg, "Desenho vetorial em milímetros."),
        ] {
            if ui.button(tr(t)).on_hover_text(tr(dica)).clicked() {
                out = Some(Pedido::Salvar { nome: nome.into(), tipo });
            }
        }
    });
    out
}

/// Desenho no painel, inteiro na largura e com zoom.
fn mostrar(ui: &mut egui::Ui, d: &Desenho, zoom: &mut f32) {
    ui.horizontal(|ui| {
        ui.label(tr("Zoom"));
        ui.add(crate::ui_ext::slider(zoom, 1.0..=6.0).show_value(false)).on_hover_text(tr("Aproxima o desenho dentro do painel; não muda o arquivo gravado."));
    });
    let (lo, mut hi) = d.caixa();
    // a caixa do desenho não conta a letra, que sobe e anda para a direita do ponto: o título saía cortado
    for t in &d.rotulos {
        hi[0] = hi[0].max(t.pos[0] + t.altura * 0.75 * t.texto.chars().count() as f64);
        hi[1] = hi[1].max(t.pos[1] + t.altura * 1.8);
    }
    let (w, h) = (((hi[0] - lo[0]) as f32).max(1.), ((hi[1] - lo[1]) as f32).max(1.));
    let largura = ui.available_width().max(100.) - 8.;
    let k = (largura / w).min(300. / h) * *zoom;
    egui::ScrollArea::both().id_salt("tubulacao_folha").max_height(320.).show(ui, |ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(w * k, h * k), egui::Sense::hover());
        let p = ui.painter_at(r.expand(2.));
        let v = ui.visuals();
        let tela = |q: &[f64; 2]| egui::pos2(r.left() + (q[0] - lo[0]) as f32 * k, r.bottom() - (q[1] - lo[1]) as f32 * k);
        let cor = |c: Camada| -> Color32 {
            match c {
                Camada::Corte => crate::theme::accent(v),
                Camada::Cota | Camada::Dobra => v.text_color(),
                Camada::Contorno | Camada::Marcacao => v.weak_text_color(),
            }
        };
        for t in &d.tracos {
            let mut pts: Vec<egui::Pos2> = t.pts.iter().map(tela).collect();
            if t.fechado {
                pts.extend(pts.first().copied());
            }
            let s = Stroke::new(if t.camada == Camada::Corte { 1.8 } else { 1. }, cor(t.camada));
            if t.tracejado {
                p.extend(egui::Shape::dashed_line(&pts, s, 4., 3.));
            } else {
                p.add(egui::Shape::line(pts, s));
            }
        }
        for t in &d.rotulos {
            // letra menor que isso vira borrão: o zoom mostra
            let px = t.altura as f32 * k * 1.35;
            if px >= 5. {
                p.text(tela(&t.pos), Align2::LEFT_BOTTOM, &t.texto, FontId::proportional(px.max(8.)), cor(t.camada));
            }
        }
    });
}

/// Refaz o desenho só quando o pedido muda.
fn folha(e: &mut Estado, chave: String, fazer: impl FnOnce() -> Result<Desenho, String>) -> Arc<Result<Desenho, String>> {
    let chave = (e.aba, chave);
    if let Some((c, f)) = &e.folha {
        if *c == chave {
            return f.clone();
        }
    }
    let f = Arc::new(fazer());
    e.folha = Some((chave, f.clone()));
    f
}

fn aba_isometrico(ui: &mut egui::Ui, e: &mut Estado, doc: &Document, lista: &[(Id, ParamRota)]) -> Option<Pedido> {
    if lista.is_empty() {
        ui.label(RichText::new(tr("Crie uma rota na primeira aba para ter o isométrico.")).weak());
        return None;
    }
    if e.rota_id.is_none() {
        e.rota_id = Some(lista[0].0);
        e.rota = lista[0].1.clone();
    }
    escolher_rota(ui, e, lista, false);
    let rota = e.rota_id?;
    // a folha muda com a rota, as conexões e o nome da peça
    let chave = format!("{rota:?}{:?}{:?}{}", ler(doc, rota), conexoes(doc), doc.name);
    let f = folha(e, chave, || isometrico(doc, rota));
    match &*f {
        Ok(d) => {
            let p = botoes_da_folha(ui, "isometrico");
            mostrar(ui, d, &mut e.zoom);
            p
        }
        Err(m) => {
            erro(ui, m);
            None
        }
    }
}

fn aba_molde(ui: &mut egui::Ui, e: &mut Estado, doc: &Document, geracao: u64) -> Option<Pedido> {
    let lidos = match &e.moldes {
        Some((g, m)) if *g == geracao => m.clone(),
        _ => {
            let m = Arc::new((st_molde::moldes(doc), st_molde::rasgos_da_estrutura(doc).iter().flat_map(|t| t.avisos.iter().map(|a| format!("{}: {a}", t.designacao)).collect::<Vec<_>>()).collect()));
            e.moldes = Some((geracao, m.clone()));
            m
        }
    };
    ui.label(RichText::new(tr("Papel para enrolar no tubo e riscar o rasgo ou a boca de lobo, em tamanho real.")).weak());
    let (moldes, avisos) = &*lidos;
    for a in avisos {
        aviso(ui, a);
    }
    if moldes.is_empty() {
        ui.label(tr("Nenhum encaixe nem rasgo de tubo neste modelo"));
        return None;
    }
    e.molde = e.molde.min(moldes.len() - 1);
    egui::ComboBox::from_id_salt("tubulacao_molde").width(300.).selected_text(moldes[e.molde].1.titulo.clone()).show_ui(ui, |ui| {
        for (k, (_, d)) in moldes.iter().enumerate() {
            ui.selectable_value(&mut e.molde, k, &d.titulo);
        }
    });
    let (nome, d) = &moldes[e.molde];
    let mut p = botoes_da_folha(ui, nome);
    if ui.button(tr("Todos em DXF…")).on_hover_text(tr("Grava, numa pasta, um DXF por molde.")).clicked() {
        p = Some(Pedido::TodosOsMoldes);
    }
    mostrar(ui, d, &mut e.zoom);
    p
}

fn aba_chicote(ui: &mut egui::Ui, e: &mut Estado, doc: &Document) -> Option<Pedido> {
    let mut pedido = None;
    let salvos = chicotes(doc);
    ui.horizontal(|ui| {
        let atual = e.chicote_id.and_then(|k| salvos.get(k)).map_or(tr("Novo chicote").to_string(), |c| c.nome.clone());
        egui::ComboBox::from_id_salt("tubulacao_chicote").selected_text(atual).show_ui(ui, |ui| {
            if ui.selectable_label(e.chicote_id.is_none(), tr("Novo chicote")).clicked() {
                e.chicote_id = None;
                e.chicote = Chicote::exemplo();
            }
            for (k, c) in salvos.iter().enumerate() {
                if ui.selectable_label(e.chicote_id == Some(k), &c.nome).clicked() {
                    e.chicote_id = Some(k);
                    e.chicote = c.clone();
                }
            }
        });
        texto(ui, &mut e.chicote.nome, 140., "Nome do chicote na prancha.");
    });
    let c = &mut e.chicote;
    egui::Grid::new("tubulacao_chicote_geral").num_columns(2).show(ui, |ui| {
        ui.label(tr("Ocupação do feixe"));
        let r = ui.add(crate::ui_ext::dv(&mut c.ocupacao).speed(0.01).range(0.1..=1.0).max_decimals(2).dica(tr("Fração do círculo do feixe que os fios ocupam. 0,7 é estimativa do programa, sem norma: meça um feixe seu e ajuste.")));
        crate::ui_ext::wheel(ui, &r, &mut c.ocupacao);
        ui.end_row();
        campo(ui, "Sobra em cada ponta", &mut c.sobra, 0., " mm", "Fio a mais em cada ponta, para crimpar e refazer.");
        campo(ui, "Raio mínimo do feixe", &mut c.raio_min_x, 0., " ×", "Menor raio de dobra, em diâmetros do feixe. Zero não avisa.");
    });
    egui::ScrollArea::vertical().id_salt("tubulacao_chicote_listas").max_height(260.).show(ui, |ui| {
        let nomes: Vec<String> = c.nos.iter().map(|n| n.nome.clone()).collect();
        let escolher_no = |ui: &mut egui::Ui, sal: (&str, usize), v: &mut usize| {
            egui::ComboBox::from_id_salt(sal).width(60.).selected_text(nomes.get(*v).cloned().unwrap_or("?".into())).show_ui(ui, |ui| {
                for (k, n) in nomes.iter().enumerate() {
                    ui.selectable_value(v, k, n);
                }
            });
        };
        egui::CollapsingHeader::new(tr("Nós")).id_salt("tub_nos").default_open(true).show(ui, |ui| {
            let mut tirar = None;
            egui::Grid::new("tub_nos_g").num_columns(5).show(ui, |ui| {
                for h in [tr("Nome"), "X", "Y", "Z"] {
                    ui.label(RichText::new(h).small().strong());
                }
                ui.end_row();
                for (k, n) in c.nos.iter_mut().enumerate() {
                    texto(ui, &mut n.nome, 50., "Nome do nó: conector ou derivação.");
                    ponto3(ui, &mut n.pos, "Posição do nó na peça, em mm.");
                    let usado = c.trechos.iter().any(|t| t.a == k || t.b == k) || c.conectores.iter().any(|q| q.no == k);
                    if ui.add_enabled(!usado, egui::Button::new("✕").small()).on_hover_text(tr("Apaga o nó. Só vale para nó sem trecho e sem conector.")).clicked() {
                        tirar = Some(k);
                    }
                    ui.end_row();
                }
            });
            if let Some(k) = tirar {
                c.nos.remove(k);
                // os índices depois dele descem um
                for i in c.trechos.iter_mut().flat_map(|t| [&mut t.a, &mut t.b]).chain(c.conectores.iter_mut().map(|q| &mut q.no)) {
                    if *i > k {
                        *i -= 1;
                    }
                }
            }
            if ui.button(tr("＋ Nó")).on_hover_text(tr("Acrescenta um nó perto do último.")).clicked() {
                let p = c.nos.last().map_or([0.; 3], |n| [n.pos[0], n.pos[1] + 100., n.pos[2]]);
                c.nos.push(No { nome: format!("N{}", c.nos.len() + 1), pos: p });
            }
        });
        egui::CollapsingHeader::new(tr("Trechos")).id_salt("tub_trechos").show(ui, |ui| {
            let mut tirar = None;
            for (k, t) in c.trechos.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    escolher_no(ui, ("tub_ta", k), &mut t.a);
                    escolher_no(ui, ("tub_tb", k), &mut t.b);
                    ui.label(tr("Raio"));
                    numero(ui, &mut t.raio, 0., "", "Raio de centro dos cantos do trecho, em mm. Zero deixa canto vivo.");
                    if ui.small_button(tr("＋ passagem")).on_hover_text(tr("Acrescenta um ponto por onde o feixe passa entre os dois nós.")).clicked() {
                        t.meio.push(t.meio.last().map_or([0.; 3], |m| [m[0], m[1] + 50., m[2]]));
                    }
                    if ui.small_button("✕").on_hover_text(tr("Apaga o trecho.")).clicked() {
                        tirar = Some(k);
                    }
                });
                let mut fora = None;
                for (i, m) in t.meio.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add_space(16.);
                        ponto3(ui, m, "Ponto de passagem do feixe, em mm.");
                        if ui.small_button("✕").on_hover_text(tr("Apaga o ponto de passagem.")).clicked() {
                            fora = Some(i);
                        }
                    });
                }
                if let Some(i) = fora {
                    t.meio.remove(i);
                }
            }
            if let Some(k) = tirar {
                c.trechos.remove(k);
            }
            if ui.add_enabled(c.nos.len() > 1, egui::Button::new(tr("＋ Trecho"))).on_hover_text(tr("Liga os dois últimos nós.")).clicked() {
                c.trechos.push(Trecho { a: c.nos.len() - 2, b: c.nos.len() - 1, ..Default::default() });
            }
        });
        egui::CollapsingHeader::new(tr("Conectores")).id_salt("tub_con").show(ui, |ui| {
            let mut tirar = None;
            let usados: Vec<String> = c.conectores.iter().map(|q| q.nome.clone()).collect();
            for (k, q) in c.conectores.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    let antes = q.nome.clone();
                    texto(ui, &mut q.nome, 60., "Nome do conector; os fios o citam por este nome.");
                    if antes != q.nome && usados.contains(&q.nome) {
                        // nome de outro conector: aceitar misturaria os fios dos dois
                        q.nome = antes;
                    } else if antes != q.nome {
                        // os fios acompanham o nome novo
                        for p in c.fios.iter_mut().flat_map(|f| [&mut f.de, &mut f.para]).filter(|p| p.0 == antes) {
                            p.0 = q.nome.clone();
                        }
                    }
                    escolher_no(ui, ("tub_cn", k), &mut q.no);
                    ui.label(tr("Pinos"));
                    let r = ui.add(crate::ui_ext::dv(&mut q.pinos).speed(0.1).range(1..=500).dica(tr("Quantos pinos o conector tem.")));
                    crate::ui_ext::wheel(ui, &r, &mut q.pinos);
                    if ui.small_button("✕").on_hover_text(tr("Apaga o conector. Os fios dele ficam e passam a dar erro até você ligá-los em outro.")).clicked() {
                        tirar = Some(k);
                    }
                });
            }
            if let Some(k) = tirar {
                c.conectores.remove(k);
            }
            if ui.add_enabled(!c.nos.is_empty(), egui::Button::new(tr("＋ Conector"))).on_hover_text(tr("Acrescenta um conector no último nó.")).clicked() {
                c.conectores.push(Conector { nome: format!("X{}", c.conectores.len() + 1), no: c.nos.len() - 1, pinos: 1 });
            }
        });
        egui::CollapsingHeader::new(tr("Fios")).id_salt("tub_fios").show(ui, |ui| {
            let mut tirar = None;
            egui::Grid::new("tub_fios_g").num_columns(8).show(ui, |ui| {
                for t in ["Fio", "De", "Pino", "Para", "Pino", "Diâmetro", "Cor", ""] {
                    ui.label(RichText::new(tr(t)).weak());
                }
                ui.end_row();
                for (k, f) in c.fios.iter_mut().enumerate() {
                    texto(ui, &mut f.nome, 40., "Nome do fio.");
                    for p in [&mut f.de, &mut f.para] {
                        texto(ui, &mut p.0, 40., "Nome do conector desta ponta.");
                        let r = ui.add(crate::ui_ext::dv(&mut p.1).speed(0.1).range(1..=500).dica(tr("Número do pino, a partir de 1.")));
                        crate::ui_ext::wheel(ui, &r, &mut p.1);
                    }
                    numero(ui, &mut f.diametro, 0., "", "Diâmetro do fio com a isolação, em mm.");
                    texto(ui, &mut f.cor, 60., "Cor da isolação.");
                    if ui.small_button("✕").on_hover_text(tr("Apaga o fio.")).clicked() {
                        tirar = Some(k);
                    }
                    ui.end_row();
                }
            });
            if let Some(k) = tirar {
                c.fios.remove(k);
            }
            ui.horizontal(|ui| {
                if ui.button(tr("＋ Fio")).on_hover_text(tr("Acrescenta um fio igual ao último, no pino seguinte.")).clicked() {
                    let mut f = c.fios.last().cloned().unwrap_or(Fio { diametro: 1.5, ..Default::default() });
                    f.nome = format!("F{}", c.fios.len() + 1);
                    f.de.1 += 1;
                    f.para.1 += 1;
                    c.fios.push(f);
                }
                if ui.button(tr("Ler CSV…")).on_hover_text(tr("Troca a lista de fios pela de um arquivo: fio; conector de; pino de; conector para; pino para; diâmetro; cor.")).clicked() {
                    pedido = Some(Pedido::LerFios);
                }
                if ui.button(tr("Gravar CSV…")).on_hover_text(tr("Grava a lista de fios com o comprimento de corte de cada um.")).clicked() {
                    pedido = Some(Pedido::GravarFios);
                }
            });
        });
    });
    ui.separator();
    if let (Ok(feixes), Ok(caminhos)) = (e.chicote.feixes(), e.chicote.caminhos()) {
        egui::CollapsingHeader::new(tr("Comprimentos")).id_salt("tub_compr").default_open(true).show(ui, |ui| {
            egui::Grid::new("tub_compr_g").num_columns(3).striped(true).show(ui, |ui| {
                for (k, f) in feixes.iter().enumerate() {
                    ui.label(e.chicote.nome_do_trecho(k));
                    ui.label(format!("{} mm", fmt(f.comprimento)));
                    ui.label(format!("{} {} mm · {} {}", tr("feixe"), fmt(f.diametro), f.fios.len(), tr("fios")));
                    ui.end_row();
                }
                for (f, c) in e.chicote.fios.iter().zip(&caminhos) {
                    ui.label(&f.nome);
                    ui.label(format!("{} mm", fmt(c.comprimento)));
                    ui.label(&f.cor);
                    ui.end_row();
                }
            });
        });
    }
    for a in e.chicote.avisos() {
        aviso(ui, &a);
    }
    egui::CollapsingHeader::new(tr("Prancha achatada")).id_salt("tub_prancha").default_open(true).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(tr("Escala 1:"));
            numero(ui, &mut e.escala, 0.1, "", "1 é tamanho real. Os comprimentos escritos são sempre os reais.");
        });
        let chave = format!("{:?}{}", e.chicote, e.escala);
        let (c, escala) = (e.chicote.clone(), e.escala);
        let f = folha(e, chave, || c.prancha(escala));
        match &*f {
            Ok(d) => {
                if let Some(p) = botoes_da_folha(ui, "prancha-chicote") {
                    pedido = Some(p);
                }
                mostrar(ui, d, &mut e.zoom);
            }
            Err(m) => erro(ui, m),
        }
    });
    pedido
}

/// Leva a aba aberta para a peça. `Ok(None)` = não havia nada a mudar.
fn aplicar(app: &mut App, e: &mut Estado) -> Result<Option<&'static str>, String> {
    if !matches!(e.aba, Aba::Rota | Aba::Chicote) {
        return Ok(None);
    }
    if app.open.frozen.is_some() {
        return Err("Revisão congelada: abra a versão de trabalho para mudar a peça".into());
    }
    let antes = app.open.doc.clone();
    if e.aba == Aba::Rota {
        let feito = match e.rota_id {
            Some(id) => {
                if ler(&antes, id).as_ref() == Some(&e.rota) {
                    return Ok(None);
                }
                atualizar(&mut app.open.doc, id, &e.rota)?;
                "Rota atualizada"
            }
            None => {
                let id = criar(&mut app.open.doc, &e.rota)?;
                e.rota_id = Some(id);
                "Rota criada"
            }
        };
        app.push_undo_pub(antes);
        return Ok(Some(feito));
    }
    // o chicote guardado tem de ter rota: fio solto ou medida errada não entra calado
    e.chicote.feixes()?;
    let mut v = chicotes(&antes);
    match e.chicote_id.filter(|k| *k < v.len()) {
        Some(k) if v[k] == e.chicote => return Ok(None),
        Some(k) => v[k] = e.chicote.clone(),
        None => {
            v.push(e.chicote.clone());
            e.chicote_id = Some(v.len() - 1);
        }
    }
    gravar(&mut app.open.doc, &v)?;
    app.push_undo_sem_recalculo(antes);
    Ok(Some("Chicote guardado na peça"))
}

fn mudar_conexoes(app: &mut App, v: &[ConexaoNaRota]) -> Result<(), String> {
    if app.open.frozen.is_some() {
        return Err("Revisão congelada: abra a versão de trabalho para mudar a peça".into());
    }
    let antes = app.open.doc.clone();
    gravar_conexoes(&mut app.open.doc, v)?;
    app.push_undo_sem_recalculo(antes);
    Ok(())
}

/// Atende o pedido de uma aba. Devolve a mensagem, ou `None` se a pessoa desistiu no diálogo.
fn atender(app: &mut App, e: &mut Estado, p: Pedido) -> Result<Option<String>, String> {
    let gravado = |c: &std::path::Path| Some(format!("{}: {}", tr("Gravado"), c.display()));
    match p {
        Pedido::PecaDaConexao => {
            let d = e.conexao.documento()?;
            let nome = format!("{}.fkp", d.name.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect::<String>());
            let Some(c) = crate::dialogo_dono::novo().add_filter("Peça Fenkra", &["fkp"]).set_file_name(nome).save_file() else { return Ok(None) };
            std::fs::write(&c, d.to_json()).map_err(|x| x.to_string())?;
            Ok(gravado(&c))
        }
        Pedido::PorNaRota => {
            let rota = e.rota_id.ok_or("escolha uma rota por pontos")?;
            let mut v = conexoes(app.doc());
            v.push(ConexaoNaRota { rota, ponto: e.ponto, conexao: e.conexao.clone() });
            mudar_conexoes(app, &v)?;
            Ok(Some(tr("Conexão posta na rota").to_string()))
        }
        Pedido::Tirar(k) => {
            let mut v = conexoes(app.doc());
            if k < v.len() {
                v.remove(k);
                mudar_conexoes(app, &v)?;
            }
            Ok(Some(tr("Conexão tirada da rota").to_string()))
        }
        Pedido::Salvar { nome, tipo } => {
            let folha = match (e.aba, &e.folha, &e.moldes) {
                (Aba::Molde, _, Some((_, m))) => m.0.get(e.molde).map(|(_, d)| d.clone()),
                (aba, Some(((de, _), f)), _) if aba == *de => (**f).as_ref().ok().cloned(),
                _ => None,
            }
            .ok_or("não há folha para gravar")?;
            let (ext, bytes) = match tipo {
                Tipo::Pdf => ("pdf", st_dobra_saida::pdf(&folha)),
                Tipo::Dxf => ("dxf", st_dobra_saida::dxf(&folha).into_bytes()),
                Tipo::Svg => ("svg", st_dobra_saida::svg(&folha).into_bytes()),
            };
            let Some(c) = crate::dialogo_dono::novo().add_filter(ext.to_uppercase(), &[ext]).set_file_name(format!("{nome}.{ext}")).save_file() else { return Ok(None) };
            std::fs::write(&c, bytes).map_err(|x| x.to_string())?;
            Ok(gravado(&c))
        }
        Pedido::TodosOsMoldes => {
            let Some(pasta) = crate::dialogo_dono::novo().pick_folder() else { return Ok(None) };
            let m = st_molde::moldes(app.doc());
            for (nome, d) in &m {
                std::fs::write(pasta.join(format!("{nome}.dxf")), st_dobra_saida::dxf(d)).map_err(|x| x.to_string())?;
            }
            Ok(Some(format!("{}: {} {}", tr("Gabaritos gravados"), m.len(), tr("arquivos"))))
        }
        Pedido::LerFios => {
            let Some(c) = crate::dialogo_dono::novo().add_filter("CSV", &["csv", "txt"]).pick_file() else { return Ok(None) };
            let t = std::fs::read_to_string(&c).map_err(|x| x.to_string())?;
            e.chicote.fios = Chicote::fios_de_csv(&t)?;
            Ok(Some(format!("{} {}", e.chicote.fios.len(), tr("fios lidos"))))
        }
        Pedido::GravarFios => {
            let t = e.chicote.csv()?;
            let Some(c) = crate::dialogo_dono::novo().add_filter("CSV", &["csv"]).set_file_name("fios.csv").save_file() else { return Ok(None) };
            std::fs::write(&c, t).map_err(|x| x.to_string())?;
            Ok(gravado(&c))
        }
    }
}

pub fn window(app: &mut App, ctx: &egui::Context) {
    if !app.tubulacao_open {
        ctx.data_mut(|d| d.remove::<Estado>(id()));
        return;
    }
    let mut e: Estado = ctx.data(|d| d.get_temp(id())).unwrap_or_else(|| inicial(app.doc()));
    let lista = rotas(app.doc());
    // a rota aberta pode ter sido apagada ou desfeita
    if e.rota_id.is_some_and(|r| !lista.iter().any(|(i, _)| *i == r)) {
        e.rota_id = None;
    }
    let geracao = app.geracao();
    let mut open = true;
    let (mut concluir, mut guardar, mut pedido) = (false, false, None);
    crate::paineis::encaixado(ctx, "tubulacao", tr("Tubulação e chicote"), &mut open, 440., |ui| {
        concluir = crate::app::done_bar(ui);
        ui.horizontal_wrapped(|ui| {
            for (aba, nome, dica) in [
                (Aba::Rota, "Rota", "Tubo dobrado por pontos, com a tabela de dobras."),
                (Aba::Conexoes, "Conexões", "Luva, cotovelo, tê, redução, tampão e flange com medidas editáveis."),
                (Aba::Isometrico, "Isométrico", "Folha da rota com medidas, lista de material e tabela de dobras."),
                (Aba::Chicote, "Chicote", "Feixe de fios com ramais, comprimento de cada fio e prancha achatada."),
                (Aba::Molde, "Molde", "Papel em tamanho real para marcar o rasgo e a boca de lobo no tubo."),
            ] {
                ui.selectable_value(&mut e.aba, aba, tr(nome)).on_hover_text(tr(dica));
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().id_salt("tubulacao_corpo").show(ui, |ui| match e.aba {
            Aba::Rota => {
                aba_rota(ui, &mut e, &lista);
                let t = if e.rota_id.is_some() { tr("Atualizar rota") } else { tr("Criar rota") };
                guardar = ui.add_enabled(e.rota.tabela().is_ok(), egui::Button::new(t)).on_hover_text(tr("Leva a rota para a peça como um tubo dobrado, que também entra na lista de corte.")).clicked();
            }
            Aba::Conexoes => pedido = aba_conexoes(ui, &mut e, app.doc(), &lista),
            Aba::Isometrico => pedido = aba_isometrico(ui, &mut e, app.doc(), &lista),
            Aba::Chicote => {
                pedido = aba_chicote(ui, &mut e, app.doc());
                guardar = ui.button(tr("Guardar chicote")).on_hover_text(tr("Grava o chicote dentro da peça. Ele aparece no 3D só enquanto este painel está aberto e não vira sólido.")).clicked();
            }
            Aba::Molde => pedido = aba_molde(ui, &mut e, app.doc(), geracao),
        });
    });
    if let Some(p) = pedido {
        match atender(app, &mut e, p) {
            Ok(Some(t)) => app.toast(t, false),
            Ok(None) => {}
            Err(t) => app.toast(format!("{}: {}", tr("Erro"), tr(&t)), true),
        }
    }
    if concluir || guardar {
        match aplicar(app, &mut e) {
            Ok(feito) => {
                if let Some(t) = feito {
                    app.toast(tr(t), false);
                }
                open &= !concluir;
            }
            // com erro o painel fica aberto, para nada do que foi digitado se perder
            Err(t) => app.toast(format!("{}: {}", tr("Erro"), tr(&t)), true),
        }
    }
    if open {
        ctx.data_mut(|d| d.insert_temp(id(), e));
    } else {
        app.tubulacao_open = false;
        ctx.data_mut(|d| d.remove::<Estado>(id()));
    }
}

/// Prévia no 3D: o eixo da rota com os pontos numerados, ou as linhas e os nós do chicote. Some com o
/// painel.
pub fn overlay(app: &App, ui: &mut egui::Ui, rect: egui::Rect, cam: &Camera) {
    if !app.tubulacao_open {
        return;
    }
    let Some(e) = ui.ctx().data(|d| d.get_temp::<Estado>(id())) else { return };
    let (linhas, marcas): (Vec<Vec<[f64; 3]>>, Vec<([f64; 3], String)>) = match e.aba {
        Aba::Chicote => (e.chicote.linhas(), e.chicote.nos.iter().map(|n| (n.pos, n.nome.clone())).collect()),
        Aba::Molde => return,
        _ => {
            // com raio que não cabe, mostra as retas entre os pontos
            let eixo = e.rota.tabela().and_then(|_| e.rota.eixo()).unwrap_or_else(|_| e.rota.pontos.clone());
            (vec![eixo], e.rota.pontos.iter().enumerate().map(|(k, p)| (*p, format!("P{}", k + 1))).collect())
        }
    };
    let projetar = |p: &[f64; 3]| cam.project(rect, glam::Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32));
    let (cor, letra) = (crate::theme::accent(ui.visuals()), ui.visuals().text_color());
    let painter = ui.painter_at(rect);
    for l in &linhas {
        let tela: Vec<egui::Pos2> = l.iter().filter_map(projetar).collect();
        if tela.len() >= 2 {
            painter.add(egui::Shape::line(tela, Stroke::new(2., cor)));
        }
    }
    for (p, nome) in &marcas {
        if let Some(q) = projetar(p) {
            painter.circle_filled(q, 3., cor);
            painter.text(q + egui::vec2(6., -6.), Align2::LEFT_BOTTOM, nome, FontId::proportional(12.), letra);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ponto_novo_sempre_vira_e_a_rota_continua_valendo() {
        let mut p = ParamRota::default();
        for _ in 0..6 {
            novo_ponto(&mut p);
            p.tabela().unwrap();
        }
        assert_eq!(p.pontos.len(), 10);
        assert_eq!(p.raios.len(), 8);
    }

    #[test]
    fn exemplo_abre_com_a_rota_o_chicote_e_os_moldes() {
        let d = exemplo();
        let e = inicial(&d);
        assert!(e.rota_id.is_some());
        assert_eq!(e.chicote_id, Some(0));
        assert_eq!(conexoes(&d).len(), 3);
        // um rasgo no Ø60 e uma boca de lobo no Ø40
        assert_eq!(st_molde::moldes(&d).len(), 2);
        assert!(isometrico(&d, e.rota_id.unwrap()).is_ok());
    }

    #[test]
    fn folha_so_e_refeita_quando_o_pedido_muda() {
        let mut e = Estado::default();
        let a = folha(&mut e, "a".into(), || Err("1".into()));
        let b = folha(&mut e, "a".into(), || Err("2".into()));
        assert!(Arc::ptr_eq(&a, &b));
        assert_eq!(*folha(&mut e, "b".into(), || Err("3".into())), Err("3".to_string()));
    }
}
