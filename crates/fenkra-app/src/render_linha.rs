// SPDX-License-Identifier: LGPL-2.1-or-later
//! B586: linha do tempo do filme. Caminho da câmera por pontos, giro, explosão e juntas correm ao mesmo
//! tempo, cada um com começo e fim. Aqui ficam o editor de faixas e a conta de cada quadro.

use crate::i18n::tr;
use crate::render_cena;
use crate::ui_ext::{dv, slider};
use eframe::egui::{self, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use fenkra_core::render_cfg::{Faixa, Filme, PontoCamera, TipoFaixa};
use fenkra_core::Id;
use fenkra_montagem::Assembly;
use fenkra_render::filme::{self, Pose};
use fenkra_render::linha::{self, Trecho};
use fenkra_render::{Affine3A, Vec3};
use std::collections::BTreeMap;

pub fn ponto_de(p: &Pose) -> PontoCamera {
    PontoCamera { alvo: p.alvo.to_array(), giro: p.giro, inclinacao: p.inclinacao, distancia: p.distancia }
}

fn pose_de(p: &PontoCamera) -> Pose {
    Pose { alvo: Vec3::from(p.alvo), giro: p.giro, inclinacao: p.inclinacao, distancia: p.distancia }
}

/// O que o filme parte de: a câmera de agora, o afastamento cheio de cada corpo e a montagem aberta.
pub struct Partida<'a> {
    pub base: Pose,
    pub afastamento: &'a [(u64, Vec3)],
    pub montagem: Option<&'a Assembly>,
}

/// A câmera e o movimento de cada corpo num quadro.
pub type Instante = (Pose, Vec<(u64, Affine3A)>);

fn trecho(f: &Faixa) -> Trecho {
    Trecho { inicio: f.inicio, fim: f.fim, de: f.de, ate: f.ate, suave: f.suave }
}

fn do_tipo(f: &Filme, t: TipoFaixa) -> Vec<&Faixa> {
    f.faixas.iter().filter(|x| x.tipo == t).collect()
}

/// Diz o que corrigir antes de filmar.
fn conferir(f: &Filme, p: &Partida) -> Result<(), String> {
    if f.faixas.is_empty() {
        return Err(tr("A linha do tempo está vazia: acrescente um movimento.").into());
    }
    for x in &f.faixas {
        if x.fim < x.inicio {
            return Err(format!("{}: {}", tr(x.tipo.nome()), tr("o fim vem antes do começo.")));
        }
        match x.tipo {
            TipoFaixa::Caminho if x.pontos.len() < 2 => return Err(tr("O caminho da câmera precisa de dois pontos ou mais: ajuste a vista e acrescente cada ponto.").into()),
            TipoFaixa::Explosao if p.afastamento.iter().all(|a| a.1.length() < 0.01) => return Err(tr("Nada para explodir: é preciso ter dois ou mais corpos ou componentes separados.").into()),
            TipoFaixa::Junta => {
                let a = p.montagem.ok_or_else(|| tr("O movimento de junta vale para montagem.").to_string())?;
                if !a.joints.iter().any(|j| Some(j.id) == x.junta && !j.suppressed && j.kind.drives() != (false, false)) {
                    return Err(tr("Escolha a junta que vai se mover.").into());
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn pose(f: &Filme, base: Pose, s: f32) -> Pose {
    let caminhos = do_tipo(f, TipoFaixa::Caminho);
    let trechos: Vec<Trecho> = caminhos.iter().map(|x| trecho(x)).collect();
    let p = linha::ativo(&trechos, s)
        .and_then(|i| linha::caminho(&caminhos[i].pontos.iter().map(pose_de).collect::<Vec<_>>(), trechos[i].fracao(s)))
        .unwrap_or(base);
    let giros: Vec<Trecho> = do_tipo(f, TipoFaixa::Giro).into_iter().map(trecho).collect();
    filme::giro(p, linha::soma(&giros, s), 1.)
}

fn abertura(f: &Filme, s: f32) -> f32 {
    linha::valor(&do_tipo(f, TipoFaixa::Explosao).into_iter().map(trecho).collect::<Vec<_>>(), s).unwrap_or(0.)
}

/// Valor de cada junta comandada no instante `s`.
fn juntas(f: &Filme, s: f32) -> BTreeMap<Id, f32> {
    let mut por_junta: BTreeMap<Id, Vec<Trecho>> = BTreeMap::new();
    for x in do_tipo(f, TipoFaixa::Junta) {
        if let Some(j) = x.junta {
            por_junta.entry(j).or_default().push(trecho(x));
        }
    }
    por_junta.into_iter().filter_map(|(j, t)| Some((j, linha::valor(&t, s)?))).collect()
}

/// Começo e fim mostram a mesma imagem? Aí o último quadro para um passo antes, para o laço não travar.
fn fecha_o_laco(f: &Filme, p: &Partida) -> bool {
    let d = f.duracao;
    let de_giro = |j: &Id| p.montagem.is_some_and(|a| a.joints.iter().any(|x| x.id == *j && x.kind.drives().0));
    linha::mesma_pose(&pose(f, p.base, 0.), &pose(f, p.base, d))
        && (abertura(f, 0.) - abertura(f, d)).abs() < 1e-3
        && juntas(f, 0.).iter().zip(juntas(f, d).iter()).all(|((j, a), (_, b))| {
            let dif = a - b;
            if de_giro(j) { ((dif + 180.).rem_euclid(360.) - 180.).abs() < 1e-2 } else { dif.abs() < 1e-3 }
        })
}

/// Todos os quadros do filme. As juntas são resolvidas em ordem, cada quadro a partir do anterior: é o
/// que mantém o mecanismo no mesmo ramo do movimento.
pub fn instantes(f: &Filme, p: &Partida) -> Result<Vec<Instante>, String> {
    conferir(f, p)?;
    let n = filme::quadros(f.duracao, f.quadros_por_segundo);
    let ciclico = fecha_o_laco(f, p);
    let mut andando = p.montagem.cloned();
    (0..n)
        .map(|i| {
            let s = filme::instante(i, n, ciclico, false) * f.duracao;
            let mut mov: BTreeMap<u64, Affine3A> = BTreeMap::new();
            let valores = juntas(f, s);
            if let (Some(a), Some(antes), false) = (andando.as_mut(), p.montagem, valores.is_empty()) {
                for j in a.joints.iter_mut() {
                    let Some(v) = valores.get(&j.id) else { continue };
                    let texto = Some(fenkra_montagem::valor_cota(*v as f64));
                    if j.kind.drives().0 {
                        j.drive_angle = texto;
                    } else {
                        j.drive_len = texto;
                    }
                }
                if !fenkra_montagem::solve::solve(a).converged {
                    return Err(format!("{} {s:.1} s. {}", tr("As juntas não chegam juntas aos valores pedidos em"), tr("Diminua o curso ou mova uma junta de cada vez.")));
                }
                for no in &a.nodes {
                    if let Some(x) = antes.nodes.iter().find(|x| x.id == no.id && x.placement != no.placement) {
                        mov.insert(no.id.0, render_cena::posicao(&no.placement) * render_cena::posicao(&x.placement).inverse());
                    }
                }
            }
            let k = abertura(f, s);
            if k != 0. {
                for (c, v) in p.afastamento {
                    let m = mov.entry(*c).or_insert(Affine3A::IDENTITY);
                    *m = Affine3A::from_translation(*v * k) * *m;
                }
            }
            Ok((pose(f, p.base, s), mov.into_iter().collect()))
        })
        .collect()
}

// ---------------------------------------------------------------- editor

/// O que está escolhido no editor (não vai para o arquivo).
#[derive(Default)]
pub struct Edicao {
    faixa: usize,
    /// instante marcado na régua, em segundos
    pub instante: f32,
}

/// Dados da tela para o editor.
pub struct Contexto<'a> {
    pub vista: Option<Pose>,
    pub cameras: &'a [Pose],
    /// juntas que se movem: (id, nome, é de giro); `None` fora de montagem
    pub juntas: Option<Vec<(Id, String, bool)>>,
}

const LINHA: f32 = 22.;
const ROTULO: f32 = 96.;

/// Passo de um décimo de segundo.
fn encaixar(s: f32) -> f32 {
    (s * 10.).round() / 10.
}

/// Régua e faixas. Arrastar o meio move a faixa; arrastar a ponta muda o começo ou o fim.
fn trilhas(ui: &mut egui::Ui, f: &mut Filme, e: &mut Edicao) {
    let dur = f.duracao.max(0.1);
    let largura = ui.available_width();
    let (tudo, regua) = ui.allocate_exact_size(Vec2::new(largura, LINHA), Sense::click_and_drag());
    let trilho = Rect::from_min_max(Pos2::new(tudo.left() + ROTULO, tudo.top()), Pos2::new(tudo.right() - 6., tudo.bottom()));
    let px = |s: f32| trilho.left() + (s / dur).clamp(0., 1.) * trilho.width();
    let v = ui.visuals().clone();
    let fraco = Stroke::new(1., v.weak_text_color());
    let passo = [0.5f32, 1., 2., 5., 10.].into_iter().find(|p| dur / p <= 8.).unwrap_or(10.);
    let mut s = 0.;
    while s <= dur + 1e-3 {
        ui.painter().line_segment([Pos2::new(px(s), trilho.bottom() - 5.), Pos2::new(px(s), trilho.bottom())], fraco);
        ui.painter().text(Pos2::new(px(s), trilho.top()), egui::Align2::CENTER_TOP, crate::ui_ext::dec(format!("{s}")), egui::FontId::proportional(10.), v.weak_text_color());
        s += passo;
    }
    if let Some(p) = regua.interact_pointer_pos() {
        e.instante = encaixar(((p.x - trilho.left()) / trilho.width().max(1.)).clamp(0., 1.) * dur);
    }
    regua.on_hover_text(tr("Clique na régua para marcar um instante."));
    for i in 0..f.faixas.len() {
        let (linha_r, _) = ui.allocate_exact_size(Vec2::new(largura, LINHA), Sense::hover());
        let nome = Rect::from_min_size(linha_r.min, Vec2::new(ROTULO - 4., LINHA));
        let x = &mut f.faixas[i];
        let r = ui.interact(nome, ui.id().with(("faixa_nome", i)), Sense::click());
        let escolhida = e.faixa == i;
        ui.painter().with_clip_rect(nome).text(nome.left_center(), egui::Align2::LEFT_CENTER, tr(x.tipo.nome()), egui::FontId::proportional(12.), if escolhida { v.strong_text_color() } else { v.text_color() });
        let barra = Rect::from_min_max(Pos2::new(px(x.inicio), linha_r.top() + 3.), Pos2::new(px(x.fim).max(px(x.inicio) + 6.), linha_r.bottom() - 3.));
        let b = ui.interact(barra.expand2(Vec2::new(4., 0.)), ui.id().with(("faixa_barra", i)), Sense::click_and_drag());
        ui.painter().line_segment([Pos2::new(trilho.left(), linha_r.center().y), Pos2::new(trilho.right(), linha_r.center().y)], fraco);
        let cor = if escolhida { v.selection.bg_fill } else { v.widgets.inactive.bg_fill };
        ui.painter().rect(barra, 3., cor, Stroke::new(1., v.widgets.inactive.fg_stroke.color), egui::StrokeKind::Inside);
        // qual parte foi pega fica guardada até soltar: 0 começo, 1 meio, 2 fim, mais a sobra do encaixe
        let id = ui.id().with(("faixa_parte", i));
        if b.drag_started() {
            let q = b.interact_pointer_pos().map_or(barra.center().x, |p| p.x);
            let parte = if q < barra.left() + 6. { 0u8 } else if q > barra.right() - 6. { 2 } else { 1 };
            ui.data_mut(|d| d.insert_temp(id, (parte, x.inicio, x.fim, 0f32)));
        }
        if b.dragged() {
            if let Some((parte, inicio, fim, andou)) = ui.data(|d| d.get_temp::<(u8, f32, f32, f32)>(id)) {
                let andou = andou + b.drag_delta().x / trilho.width().max(1.) * dur;
                ui.data_mut(|d| d.insert_temp(id, (parte, inicio, fim, andou)));
                match parte {
                    0 => x.inicio = encaixar(inicio + andou).clamp(0., x.fim.max(0.)),
                    2 => x.fim = encaixar(fim + andou).clamp(x.inicio, dur.max(x.inicio)),
                    _ => {
                        let k = encaixar(andou).clamp(-inicio, (dur - fim).max(-inicio));
                        (x.inicio, x.fim) = (inicio + k, fim + k);
                    }
                }
            }
        }
        if r.clicked() || b.clicked() || b.drag_started() {
            e.faixa = i;
        }
        b.on_hover_text(tr("Arraste o meio para mover e as pontas para mudar o começo ou o fim."));
        ui.painter().line_segment([Pos2::new(px(e.instante), linha_r.top()), Pos2::new(px(e.instante), linha_r.bottom())], Stroke::new(1.5, v.strong_text_color()));
    }
}

/// Lista de pontos do caminho da câmera.
fn pontos(ui: &mut egui::Ui, x: &mut Faixa, c: &Contexto) {
    ui.label(RichText::new(tr("Ajuste a vista e acrescente cada ponto. A câmera passa por todos sem parar.")).small().weak());
    let (mut apagar, mut subir) = (None, None);
    for (i, p) in x.pontos.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.label(format!("{} {}", tr("Ponto"), i + 1));
            if ui.add_enabled(i > 0, egui::Button::new("↑")).on_hover_text(tr("Passar por este ponto antes")).clicked() {
                subir = Some(i);
            }
            if ui.add_enabled(c.vista.is_some(), egui::Button::new(tr("Trocar"))).on_hover_text(tr("Põe a vista de agora neste ponto.")).clicked() {
                if let Some(v) = &c.vista {
                    *p = ponto_de(v);
                }
            }
            if ui.button("×").on_hover_text(tr("Tirar este ponto")).clicked() {
                apagar = Some(i);
            }
        });
    }
    if let Some(i) = subir {
        x.pontos.swap(i, i - 1);
    }
    if let Some(i) = apagar {
        x.pontos.remove(i);
    }
    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled(c.vista.is_some(), egui::Button::new(tr("+ Vista de agora"))).on_hover_text(tr("Acrescenta a vista de agora no fim do caminho.")).clicked() {
            x.pontos.extend(c.vista.as_ref().map(ponto_de));
        }
        if ui.add_enabled(!c.cameras.is_empty(), egui::Button::new(tr("+ Câmeras salvas"))).on_hover_text(tr("Acrescenta as câmeras guardadas na Cena, na ordem.")).clicked() {
            x.pontos.extend(c.cameras.iter().map(ponto_de));
        }
    });
}

/// Editor completo. Devolve verdadeiro quando a pessoa pede para ver o instante marcado.
pub fn editor(ui: &mut egui::Ui, f: &mut Filme, e: &mut Edicao, c: &Contexto) -> bool {
    ui.horizontal_wrapped(|ui| {
        for t in TipoFaixa::TODOS {
            let pode = t != TipoFaixa::Junta || c.juntas.as_ref().is_some_and(|j| !j.is_empty());
            let dica = if pode { "Acrescenta este movimento à linha do tempo." } else { "O movimento de junta pede uma montagem com junta de giro ou de curso." };
            if ui.add_enabled(pode, egui::Button::new(format!("+ {}", tr(t.nome())))).on_hover_text(tr(dica)).on_disabled_hover_text(tr(dica)).clicked() {
                let mut nova = Faixa::nova(t, f.duracao);
                if t == TipoFaixa::Junta {
                    nova.junta = c.juntas.as_ref().and_then(|j| j.first()).map(|j| j.0);
                }
                f.faixas.push(nova);
                e.faixa = f.faixas.len() - 1;
            }
        }
    });
    if f.faixas.is_empty() {
        ui.label(RichText::new(tr("Acrescente os movimentos. Eles podem correr ao mesmo tempo.")).small().weak());
        return false;
    }
    e.instante = e.instante.clamp(0., f.duracao);
    trilhas(ui, f, e);
    let ver = ui.button(format!("{} {} s", tr("Ver o instante"), crate::ui_ext::dec(format!("{:.1}", e.instante)))).on_hover_text(tr("Calcula um quadro pequeno do instante marcado na régua.")).clicked();
    e.faixa = e.faixa.min(f.faixas.len() - 1);
    let dur = f.duracao;
    let mut apagar = false;
    let x = &mut f.faixas[e.faixa];
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr(x.tipo.nome())).strong());
        apagar = ui.button(tr("Tirar")).on_hover_text(tr("Tira este movimento da linha do tempo.")).clicked();
    });
    ui.horizontal(|ui| {
        ui.label(tr("Começa"));
        ui.add(dv(&mut x.inicio).suffix(" s").dica(tr("Instante em que o movimento começa. Exemplo: 1.")));
        ui.label(tr("Termina"));
        ui.add(dv(&mut x.fim).suffix(" s").dica(tr("Instante em que o movimento termina. Exemplo: 3.")));
    });
    x.inicio = x.inicio.clamp(0., dur);
    x.fim = x.fim.clamp(x.inicio, dur.max(x.inicio));
    match x.tipo {
        TipoFaixa::Giro => {
            ui.add(slider(&mut x.ate, -720.0..=720.0).suffix("°").text(tr("Volta"))).on_hover_text(tr("360 dá a volta inteira e fecha o laço."));
        }
        TipoFaixa::Caminho => pontos(ui, x, c),
        TipoFaixa::Explosao => {
            ui.add(slider(&mut x.de, 0.0..=3.0).text(tr("Afastamento no começo"))).on_hover_text(tr("0 é montada. Para montar de volta, ponha 1 aqui e 0 no fim."));
            ui.add(slider(&mut x.ate, 0.0..=3.0).text(tr("Afastamento no fim"))).on_hover_text(tr("Quanto as peças se afastam. 1 dobra a distância ao centro."));
        }
        TipoFaixa::Junta => {
            let lista = c.juntas.as_deref().unwrap_or(&[]);
            let atual = lista.iter().find(|j| Some(j.0) == x.junta);
            let sufixo = if atual.is_none_or(|j| j.2) { "°" } else { " mm" };
            egui::ComboBox::from_id_salt("faixa_junta").selected_text(atual.map_or(tr("Junta"), |j| j.1.as_str())).show_ui(ui, |ui| {
                for j in lista {
                    ui.selectable_value(&mut x.junta, Some(j.0), &j.1);
                }
            });
            ui.horizontal(|ui| {
                ui.label(tr("De"));
                ui.add(dv(&mut x.de).suffix(sufixo).dica(tr("Valor no começo. Exemplo: 0.")));
                ui.label(tr("Até"));
                ui.add(dv(&mut x.ate).suffix(sufixo).dica(tr("Valor no fim. Exemplo: 90.")));
            });
        }
    }
    ui.checkbox(&mut x.suave, tr("Começar e terminar devagar"));
    if apagar {
        f.faixas.remove(e.faixa);
    }
    ver
}

/// Muda a duração do filme e estica as faixas na mesma proporção.
pub fn mudar_duracao(f: &mut Filme, nova: f32) {
    let k = nova / f.duracao.max(1e-3);
    for x in &mut f.faixas {
        x.inicio = encaixar(x.inicio * k);
        x.fim = encaixar(x.fim * k).min(nova);
    }
    f.duracao = nova;
}

#[cfg(test)]
mod testes {
    use super::*;
    use fenkra_montagem::kin::{JFrame, JRef, JointKind};
    use fenkra_montagem::{NodeKind, Placement};

    fn base() -> Pose {
        Pose { alvo: Vec3::ZERO, giro: 0.4, inclinacao: 0.3, distancia: 300. }
    }

    /// Base fixa e braço que gira em Z pela origem.
    fn manivela() -> (Assembly, Id, Id) {
        let mut a = Assembly::new("manivela");
        let b = a.add_component("Base", NodeKind::Part { path: "b".into() }, Placement::default(), None);
        let c = a.add_component("Braço", NodeKind::Part { path: "c".into() }, Placement::default(), None);
        let f = JFrame::from_axis([0.; 3], [0., 0., 1.]);
        let j = a.add_joint(JointKind::Revolute, JRef { comp: b, frame: f }, JRef { comp: c, frame: f });
        (a, c, j)
    }

    /// Tudo junto em 4 s a 10 qps (40 quadros): volta completa de 0 a 4 s, explosão de 0 a 2 s e montagem
    /// de 2 a 4 s, junta de 0° a 90° de 0 a 2 s e de volta de 2 a 4 s. Começo e fim são iguais, então o
    /// laço fecha: quadro 0 na base, quadro 10 em 1 s (câmera a 90°, meia explosão, junta em 45°) e
    /// quadro 20 em 2 s (180°, explosão cheia, junta em 90°). O ponto (10, 0, 0) do braço vai para
    /// (0, 10, 0) e sobe os 50 mm do afastamento.
    #[test]
    fn volta_explosao_e_junta_na_mesma_linha() {
        let (a, braco, j) = manivela();
        let faixa = |tipo, inicio, fim, de, ate| Faixa { tipo, inicio, fim, de, ate, junta: Some(j), ..Default::default() };
        use TipoFaixa::*;
        let f = Filme { duracao: 4., quadros_por_segundo: 10, faixas: vec![faixa(Giro, 0., 4., 0., 360.), faixa(Explosao, 0., 2., 0., 1.), faixa(Explosao, 2., 4., 1., 0.), faixa(Junta, 0., 2., 0., 90.), faixa(Junta, 2., 4., 90., 0.)], ..Default::default() };
        let afastamento = [(braco.0, Vec3::Z * 50.)];
        let q = instantes(&f, &Partida { base: base(), afastamento: &afastamento, montagem: Some(&a) }).unwrap();
        assert_eq!(q.len(), 40);
        let giro = |i: usize| (q[i].0.giro - 0.4).to_degrees();
        assert!(giro(0).abs() < 1e-3 && (giro(10) - 90.).abs() < 1e-2 && (giro(20) - 180.).abs() < 1e-2 && (giro(39) - 351.).abs() < 1e-2);
        let ponto = |i: usize| q[i].1.iter().find(|m| m.0 == braco.0).map_or(Vec3::X * 10., |m| m.1.transform_point3(Vec3::X * 10.));
        assert!((ponto(0) - Vec3::X * 10.).length() < 1e-3, "{}", ponto(0));
        let r = 10. * std::f32::consts::FRAC_1_SQRT_2;
        assert!((ponto(10) - Vec3::new(r, r, 25.)).length() < 1e-2, "{}", ponto(10));
        assert!((ponto(20) - Vec3::new(0., 10., 50.)).length() < 1e-2, "{}", ponto(20));
        // a montagem de quem chamou não sai do lugar
        assert!(a.nodes.iter().all(|n| n.placement == Placement::default()));
    }

    /// Caminho aberto: o primeiro quadro é o primeiro ponto e o último quadro, o último ponto.
    #[test]
    fn caminho_vai_de_ponta_a_ponta() {
        let fim = Pose { alvo: Vec3::X * 20., giro: 1.4, inclinacao: 0.6, distancia: 120. };
        let meio = Pose { giro: 0.9, ..base() };
        let f = Filme { duracao: 3., quadros_por_segundo: 8, faixas: vec![Faixa { pontos: [base(), meio, fim].iter().map(ponto_de).collect(), ..Faixa::nova(TipoFaixa::Caminho, 3.) }], ..Default::default() };
        let q = instantes(&f, &Partida { base: meio, afastamento: &[], montagem: None }).unwrap();
        assert_eq!(q.len(), 24);
        assert!(linha::mesma_pose(&q[0].0, &base()) && linha::mesma_pose(&q[23].0, &fim), "{:?}", q[23].0);
        assert!(q.iter().all(|x| x.1.is_empty()));
    }

    #[test]
    fn entrada_errada_diz_o_que_corrigir() {
        let p = Partida { base: base(), afastamento: &[], montagem: None };
        let com = |x: Vec<Faixa>| instantes(&Filme { faixas: x, ..Default::default() }, &p).unwrap_err();
        assert!(com(vec![]).contains("vazia"));
        assert!(com(vec![Faixa::nova(TipoFaixa::Caminho, 4.)]).contains("dois pontos"));
        assert!(com(vec![Faixa::nova(TipoFaixa::Explosao, 4.)]).contains("explodir"));
        assert!(com(vec![Faixa::nova(TipoFaixa::Junta, 4.)]).contains("montagem"));
        assert!(com(vec![Faixa { inicio: 3., fim: 1., ..Default::default() }]).contains("antes do começo"));
    }

    #[test]
    fn duracao_nova_estica_as_faixas() {
        let mut f = Filme { duracao: 4., faixas: vec![Faixa { inicio: 1., fim: 4., ..Default::default() }], ..Default::default() };
        mudar_duracao(&mut f, 8.);
        assert_eq!((f.duracao, f.faixas[0].inicio, f.faixas[0].fim), (8., 2., 8.));
    }

    /// O editor desenha com cada tipo de faixa escolhido, sem mudar o filme.
    #[test]
    fn editor_desenha_todas_as_faixas() {
        let mut f = Filme { faixas: TipoFaixa::TODOS.iter().map(|t| Faixa::nova(*t, 4.)).collect(), ..Default::default() };
        let antes = f.clone();
        for i in 0..4 {
            let mut e = Edicao { faixa: i, instante: 1. };
            let ctx = egui::Context::default();
            let mut saida = ctx.run_ui(egui::RawInput::default(), |ui| {
                let c = Contexto { vista: Some(base()), cameras: &[], juntas: Some(vec![(Id(1), "Eixo".into(), true)]) };
                assert!(!editor(ui, &mut f, &mut e, &c));
            });
            saida.textures_delta.clear();
        }
        assert_eq!(f, antes);
    }
}
