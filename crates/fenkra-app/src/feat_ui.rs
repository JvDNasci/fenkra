// SPDX-License-Identifier: LGPL-2.1-or-later
//! Painéis das features de forma, acabamento e transformação: nervura/rasgo, multi-seções,
//! primitivas, casca, ângulo de saída, espessura, padrões, espelho, escala, reforço e rosca,
//! além das opções extras de extrusão, revolução, filete e chanfro.

use crate::campo_unico as cu;
use crate::editor::{expr, icon_choice, plane_combo, section};
use crate::entradas::Espera;
use crate::geo_ui::{self, Seed};
use eframe::egui::{self, Color32, RichText};
use fenkra_core::*;
use std::collections::HashMap;
use crate::i18n::tr;

type Vars = HashMap<String, f64>;

/// Comandos que geram forma (podem ser repetidos por padrões e espelho).
pub fn is_shape(k: &FeatureKind) -> bool {
    matches!(
        k,
        FeatureKind::Extrude(_) | FeatureKind::Revolve(_) | FeatureKind::Hole(_) | FeatureKind::Sweep(_) | FeatureKind::Loft(_) | FeatureKind::Primitive(_) | FeatureKind::Stiffener(_) | FeatureKind::Thickness(_) | FeatureKind::Plastico(_)
    )
}

/// Comandos em que clicar numa face na viewport (com o comando aberto) acrescenta a face. A resposta
/// sai do descritor do comando (`contrato::quer_face`): quem declara um campo de face entra sozinho.
pub fn wants_faces(k: &FeatureKind) -> bool {
    crate::contrato::quer_face(crate::contrato::Alvo::Feature(k))
}

/// Acrescenta (ou, na rosca, troca) a face clicada no comando.
pub fn add_face(k: &mut FeatureKind, p: [f64; 3]) {
    match k {
        FeatureKind::Shell(s) => s.faces.push(p),
        FeatureKind::Draft(d) => d.faces.push(p),
        FeatureKind::Thickness(t) => t.faces.push(p),
        FeatureKind::DirectEdit(d) => d.faces.push(p),
        FeatureKind::Thread(t) => {
            t.face = p;
            // face nova: a chave v2 é refeita pelo próximo cálculo (promoção)
            t.face_key = None;
        }
        // B255: o clique na face da ponta grava o ponto dela; o recálculo acha a ponta que a tem
        FeatureKind::StructPlate(pl) => pl.at = p,
        FeatureKind::StructLigacao(l) => l.clique = Some(p),
        FeatureKind::StructWeld(w) => w.adicionar(p, None),
        FeatureKind::SmFlangedHole(h) => h.points.push(p),
        // B90: cada clique na face é um furo novo, normal à superfície no ponto clicado
        FeatureKind::Hole(h) => {
            h.points.retain(|q| !matches!(q, PointRef::Origin));
            h.points.push(PointRef::Fixed(p));
            if crate::slots::is_unset(h.sketch) {
                h.sketch = Id(0);
            }
        }
        FeatureKind::SmCornerRelief(c) => c.at = p,
        FeatureKind::SmCornerClose(c) => c.at = p,
        // B522: no modo sólido maciço, o clique escolhe a face a abrir; fora dele, a face fixa
        FeatureKind::SmConvert(c) if c.solido => c.open_faces.push(p),
        FeatureKind::SmConvert(c) => c.face = p,
        FeatureKind::SmArcSlot(c) => c.center = p,
        FeatureKind::SmSurfFlange(c) => c.face = p,
        // face-face: as duas últimas faces clicadas; completo: meio, lado 1, lado 2 (na ordem do clique)
        // as chaves v2 andam junto com os pontos; a da face nova vem do próximo cálculo (promoção)
        FeatureKind::Fillet(o) => {
            let n = match &mut o.mode {
                EdgeMode::FaceFace(a, b) => {
                    *a = *b;
                    *b = p;
                    2
                }
                EdgeMode::FullRound { mid, a, b } => {
                    *mid = *a;
                    *a = *b;
                    *b = p;
                    3
                }
                _ => 0,
            };
            if n > 0 {
                let mut k = std::mem::take(&mut o.extra.face_keys);
                k.resize(n, None);
                k.remove(0);
                k.push(None);
                o.extra.face_keys = k;
            }
        }
        _ => {}
    }
}

/// Alterna a face (para listas de faces): se já está escolhida (mesma face do corpo), tira.
/// `key` é a chave v2 da face clicada (o picking sabe o dono e o papel dela); as chaves das outras
/// faces da lista acompanham os pontos delas.
pub fn toggle_face(k: &mut FeatureKind, p: [f64; 3], key: Option<FaceKey>, same: impl Fn([f64; 3], [f64; 3]) -> bool) {
    // cordão de solda: duas listas numa só, o clique vai para o conjunto ativo
    if let FeatureKind::StructWeld(w) = k {
        crate::st_solda_ui::alternar_face(w, p, key, same);
        return;
    }
    let list = match k {
        FeatureKind::Shell(s) => Some((&mut s.faces, &mut s.face_keys)),
        FeatureKind::Draft(d) => Some((&mut d.faces, &mut d.face_keys)),
        FeatureKind::Thickness(t) => Some((&mut t.faces, &mut t.face_keys)),
        FeatureKind::DirectEdit(d) => Some((&mut d.faces, &mut d.face_keys)),
        _ => None,
    };
    match list {
        Some((l, keys)) => {
            let before = l.clone();
            match l.iter().position(|q| same(*q, p)) {
                Some(i) => {
                    l.remove(i);
                }
                None => l.push(p),
            }
            let mut carried = carry_keys(&before, keys, l);
            if l.len() == before.len() + 1 {
                if let Some(last) = carried.last_mut() {
                    *last = key;
                }
            }
            *keys = carried;
        }
        None => add_face(k, p),
    }
}

/// Pontos das faces escolhidas (para marcar na viewport).
pub fn face_marks(k: &FeatureKind) -> Vec<[f64; 3]> {
    match k {
        FeatureKind::Shell(s) => s.faces.clone(),
        FeatureKind::Draft(d) => d.faces.clone(),
        FeatureKind::Thickness(t) => t.faces.clone(),
        FeatureKind::DirectEdit(d) => d.faces.clone(),
        FeatureKind::Thread(t) => vec![t.face],
        FeatureKind::StructPlate(pl) => vec![pl.at],
        FeatureKind::StructWeld(w) => w.faces.clone(),
        FeatureKind::Fillet(o) => match o.mode {
            EdgeMode::FaceFace(a, b) => vec![a, b],
            EdgeMode::FullRound { mid, a, b } => vec![mid, a, b],
            _ => vec![],
        },
        _ => vec![],
    }
}

pub(crate) fn faces_ui(ui: &mut egui::Ui, doc: &Document, faces: &mut Vec<[f64; 3]>, keys: &[Option<fenkra_core::FaceKey>], picked: &[[f64; 3]]) {
    cu::faces(ui, "faces", "Faces", doc, faces, keys, picked);
}

fn op_choice(ui: &mut egui::Ui, op: &mut BoolOp, add: (&str, &str), cut: (&str, &str)) {
    let opts = [(add.0, add.1, "acrescenta material", *op != BoolOp::Cut), (cut.0, cut.1, "remove material", *op == BoolOp::Cut)];
    if let Some(i) = icon_choice(ui, &opts) {
        *op = if i == 0 { BoolOp::Add } else { BoolOp::Cut };
    }
}

fn thin_ui(ui: &mut egui::Ui, thin: &mut Option<String>, vars: &Vars) {
    let mut on = thin.is_some();
    if crate::editor::check(ui, &mut on, "parede fina (thin)").changed() {
        *thin = on.then(|| "2".into());
    }
    if let Some(t) = thin {
        expr(ui, "Espessura", t, vars, "mm");
    }
}

/// Parede fina com o lado (num perfil aberto: um lado, o outro ou simétrica).
fn thin_side_ui(ui: &mut egui::Ui, thin: &mut Option<String>, side: &mut u8, vars: &Vars) {
    thin_ui(ui, thin, vars);
    if thin.is_some() {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Lado"));
            ui.radio_value(side, 0, tr("um lado"));
            ui.radio_value(side, 1, tr("outro lado"));
            ui.radio_value(side, 2, tr("simétrica"));
        });
        ui.label(RichText::new(tr("Num perfil aberto, a parede fecha o contorno com essa espessura (vale para recorte também). Perfil aberto sem parede fina usa 1 mm.")).weak().small());
    }
}

/// Lista de comandos de forma (antes deste) a repetir; vazia = corpo inteiro.
fn sources_ui(ui: &mut egui::Ui, doc: &Document, idx: usize, sources: &mut Vec<Id>) {
    section(ui, "O que repetir");
    ui.label(RichText::new(tr(if sources.is_empty() { "Corpo inteiro (nenhum comando marcado)" } else { "Comandos marcados" })).weak().small());
    let candidatos: Vec<(Id, String)> = doc.features[..idx.min(doc.features.len())].iter().filter(|f| is_shape(&f.kind)).map(|f| (f.id, format!("{} {}", f.kind.icon(), f.name))).collect();
    cu::recursos(ui, "fontes", "Comandos a repetir", sources, &candidatos);
}

pub(crate) fn sketch_pick(ui: &mut egui::Ui, salt: &str, label: &str, doc: &Document, before: usize, s: &mut Id) {
    cu::sketch(ui, salt, label, doc, before, s);
}

/// Suporte dos modos perfil e superfície do comando de aba unificado (B31), antes da barra de
/// modos; o do modo "Arestas" (reta, curva e laço) é a lista de `chapa_unif_ui::suporte` (B560).
fn suporte_aba_modos(ui: &mut egui::Ui, doc: &Document, idx: usize, me: Id, kind: &mut FeatureKind, seed: &Seed) {
    match kind {
        FeatureKind::SmProfileFlange(p) => {
            section(ui, "Suporte");
            sketch_pick(ui, "smp_sk", "Perfil (aberto)", doc, idx, &mut p.sketch);
        }
        FeatureKind::SmSurfFlange(sf) => {
            section(ui, "Suporte");
            let (nome, dica) = (ancora(doc, me, "face", sf.face), crate::ref_nome::dica_face_em(sf.face));
            cu::do_modelo(ui, "face", "Face da web", Espera::Face, &mut sf.face, [0.; 3], &[], nome, dica);
            crate::geo_ui::surf_slot(ui, "smsf_sup", "Superfície", doc, me, &mut sf.support, seed);
        }
        _ => {}
    }
}

/// Painel das features novas. Devolve false se `kind` não é uma delas.
#[allow(clippy::too_many_arguments)]
pub fn panel(ui: &mut egui::Ui, doc: &Document, idx: usize, me: Id, kind: &mut FeatureKind, vars: &Vars, picked_faces: &[[f64; 3]], seed: &Seed) -> bool {
    // comando de aba unificado (B31): Suporte, Modo, Parâmetros e Avançado
    crate::chapa_unif_ui::suporte(ui, doc, kind);
    suporte_aba_modos(ui, doc, idx, me, kind, seed);
    crate::chapa_laco_ui::quem(ui, me, kind);
    crate::chapa_unif_ui::modos(ui, kind);
    match kind {
        FeatureKind::Forma(fm) => {
            crate::forma_ui::painel(ui, doc, fm, vars);
            if let Some(c) = &mut fm.conversao {
                section(ui, "Conversão");
                expr(ui, "Tolerância", &mut c.tol, vars, "mm");
                ui.checkbox(&mut c.faces_lisas, tr("Faces lisas")).on_hover_text(tr("Junta os remendos vizinhos numa face só, sem as arestas internas. Desligado, sai uma face por remendo"));
            }
        }
        FeatureKind::Sweep(w) => {
            section(ui, "Tipo");
            op_choice(ui, &mut w.op, ("nervura", "Nervura"), ("rasgo_varrido", "Rasgo"));
            section(ui, "Perfil e guia");
            sketch_pick(ui, "sw_sk", "Perfil", doc, idx, &mut w.sketch);
            geo_ui::curve_slot(ui, "sw_spine", "Curva guia", doc, me, &mut w.spine, seed);
            ui.horizontal(|ui| {
                ui.add_sized([96., 18.], egui::Label::new(tr("Orientação")));
                ui.radio_value(&mut w.mode, SweepMode::Corrigido, tr("acompanha"));
                ui.radio_value(&mut w.mode, SweepMode::Fixo, tr("fixa"));
                ui.radio_value(&mut w.mode, SweepMode::Frenet, tr("Frenet"));
            });
            thin_ui(ui, &mut w.thin, vars);
            ui.label(RichText::new(tr("O perfil deve estar no início da curva guia, de preferência num plano normal a ela (Plano → Normal à curva).")).weak().small());
        }
        FeatureKind::Loft(l) => {
            section(ui, "Tipo");
            op_choice(ui, &mut l.op, ("multisecoes", "Multi-seções"), ("multisecoes_remover", "Remover"));
            loft_secoes(ui, doc, idx, &mut l.sections);
            crate::editor::check(ui, &mut l.ruled, "faces retas entre perfis (regrada)");
            crate::editor::check(ui, &mut l.closed, "fechada (volta ao primeiro perfil)");
            crate::loft_3d::painel(ui, l, vars);
        }
        FeatureKind::Primitive(p) => {
            section(ui, "Forma");
            let opts: Vec<(&str, &str, &str, bool)> = PrimKind::ALL.iter().map(|k| (prim_icon(*k), k.label(), "", *k == p.kind)).collect();
            if let Some(i) = icon_choice(ui, &opts) {
                p.kind = PrimKind::ALL[i];
            }
            op_choice(ui, &mut p.op, ("op_adicionar", "Adicionar"), ("op_remover", "Remover"));
            section(ui, "Posição");
            plane_combo(ui, "pr_pl", "Plano", doc, &mut p.plane, None, Some(crate::slots::plane()));
            section(ui, "Medidas");
            let names = p.kind.params();
            for (e, n) in [&mut p.a, &mut p.b, &mut p.c, &mut p.d].into_iter().zip(names) {
                if !n.is_empty() {
                    expr(ui, n, e, vars, if n == "Lados" { "" } else { "mm" });
                }
            }
        }
        FeatureKind::Shell(s) => {
            crate::plastico_ui::campo(ui, doc.plastico.as_ref(), "Espessura", &mut s.thickness, fenkra_core::regra_plastica::Grandeza::Parede, vars, "mm");
            crate::inverter::botao(ui, &mut s.outward);
            ui.label(RichText::new(tr(if s.outward { "Parede para fora: mantém o volume interno." } else { "Parede para dentro: mantém a medida de fora." })).weak().small());
            crate::editor::check(ui, &mut s.closed, "esvaziar sem abrir faces (cavidade fechada)");
            if s.closed {
                ui.label(RichText::new(tr("Sem face aberta: o corpo vira uma casca com a cavidade fechada por dentro.")).weak().small());
            } else {
                crate::selecao_regras::regra_faces_ui(ui, doc, &mut s.regras, &s.faces, &s.face_keys);
                let before = s.faces.clone();
                faces_ui(ui, doc, &mut s.faces, &s.face_keys, picked_faces);
                if before != s.faces {
                    s.face_keys = carry_keys(&before, &s.face_keys, &s.faces);
                }
                crate::selecao_regras::acompanhar_sementes(&mut s.regras, &before, &s.faces);
                ui.label(RichText::new(tr("As faces escolhidas ficam abertas; o resto vira parede com a espessura.")).weak().small());
                ui.label(RichText::new(tr("Espessura por face")).strong());
                let mut tirar = None;
                for (i, e) in s.espessuras.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        expr(ui, "Face", &mut e.valor, vars, "mm");
                        if ui.small_button("✖").on_hover_text(tr("A face volta à espessura geral.")).clicked() {
                            tirar = Some(i);
                        }
                    });
                }
                if let Some(i) = tirar {
                    s.espessuras.remove(i);
                }
                let nova = picked_faces.iter().rev().find(|p| !s.faces.contains(p) && !s.espessuras.iter().any(|e| e.ponto == **p)).copied();
                if ui.add_enabled(nova.is_some(), egui::Button::new(tr("+ Face selecionada"))).on_hover_text(tr("Selecione uma face de parede: ela ganha espessura própria.")).clicked() {
                    s.espessuras.extend(nova.map(|ponto| EspessuraFace { ponto, valor: s.thickness.clone() }));
                }
            }
            let chave = crate::previa::chave_secao();
            let mut corte = ui.ctx().data(|d| d.get_temp::<bool>(chave)).unwrap_or(false);
            if crate::editor::check(ui, &mut corte, "corte de seção na prévia").on_hover_text(tr("Esconde a metade da frente enquanto o comando está aberto, para ver a parede. Não muda a peça.")).changed() {
                ui.ctx().data_mut(|d| d.insert_temp(chave, corte));
            }
        }
        FeatureKind::Draft(d) => {
            crate::plastico_ui::campo(ui, doc.plastico.as_ref(), "Ângulo", &mut d.angle, fenkra_core::regra_plastica::Grandeza::Saida, vars, "°");
            plane_combo(ui, "dr_pl", "Plano neutro", doc, &mut d.neutral, None, Some(crate::slots::plane()));
            crate::inverter::botao(ui, &mut d.reverse);
            crate::selecao_regras::regra_faces_ui(ui, doc, &mut d.regras, &d.faces, &d.face_keys);
            let before = d.faces.clone();
            faces_ui(ui, doc, &mut d.faces, &d.face_keys, picked_faces);
            if before != d.faces {
                d.face_keys = carry_keys(&before, &d.face_keys, &d.faces);
            }
            crate::selecao_regras::acompanhar_sementes(&mut d.regras, &before, &d.faces);
            ui.label(RichText::new(tr("Inclina as faces a partir do plano neutro; a extração segue a normal dele.")).weak().small());
        }
        // pendências das ondas 1 e 2 (ADR 0107): irmã do Engrossar superfície, com as mesmas seções e
        // nomes (Espessura, "⇄ Inverter direção", Operação). A camada de uma face sólida só tem um lado
        // útil: para fora ela acrescenta, para dentro remove; por isso o inverter e a operação ligam ao
        // mesmo campo (`remove`), e Dois lados e Simétrico não se aplicam (ver `paridade_espessar`)
        FeatureKind::Thickness(t) => {
            section(ui, "Faces");
            crate::selecao_regras::regra_faces_ui(ui, doc, &mut t.regras, &t.faces, &t.face_keys);
            let before = t.faces.clone();
            faces_ui(ui, doc, &mut t.faces, &t.face_keys, picked_faces);
            if before != t.faces {
                t.face_keys = carry_keys(&before, &t.face_keys, &t.faces);
            }
            crate::selecao_regras::acompanhar_sementes(&mut t.regras, &before, &t.faces);
            section(ui, "Espessura");
            expr(ui, "Espessura", &mut t.value, vars, "mm");
            crate::inverter::botao(ui, &mut t.remove);
            ui.label(RichText::new(tr("A seta do 3D mostra para onde a camada cresce; inverter leva a camada para dentro da peça (remove). Valor negativo também remove.")).weak().small());
            operacao_da_camada(ui, &mut t.remove);
        }
        FeatureKind::DirectEdit(e) => crate::edicao_direta_ui::painel(ui, doc, me, e, vars, picked_faces, seed),
        FeatureKind::Pattern(p) => {
            section(ui, "Tipo");
            let cur = match p.kind {
                PatternKind::Linear { .. } => 0,
                PatternKind::Circular { .. } => 1,
                PatternKind::Points { .. } => 2,
                PatternKind::Curve { .. } => 3,
            };
            let opts = [
                ("padrao_linear", "Linear", "Uma ou duas direções", cur == 0),
                ("padrao_circular", "Circular", "Em volta de um eixo", cur == 1),
                ("padrao_pontos", "Por pontos", "Nos pontos escolhidos", cur == 2),
                ("padrao_curva", "Ao longo de curva", "Acompanha uma curva ou aresta", cur == 3),
            ];
            if let Some(i) = icon_choice(ui, &opts) {
                if i != cur {
                    p.kind = default_pattern(i, seed);
                }
            }
            section(ui, "Definição");
            match &mut p.kind {
                PatternKind::Linear { dir, count, spacing, dir2, count2, spacing2, total } => {
                    geo_ui::axis_slot(ui, "pt_d1", "Direção 1", doc, me, dir, seed);
                    expr(ui, "Quantidade", count, vars, "");
                    ui.horizontal_wrapped(|ui| {
                        ui.radio_value(total, false, tr("espaçamento"));
                        ui.radio_value(total, true, tr("comprimento total"));
                    });
                    expr(ui, if *total { "Comprimento total" } else { "Espaçamento" }, spacing, vars, "mm");
                    crate::inverter::botao_do_sinal(ui, spacing, None);
                    let mut two = dir2.is_some();
                    if crate::editor::check(ui, &mut two, "segunda direção").changed() {
                        *dir2 = two.then_some(AxisRef::Origin(OriginAxis::Y));
                    }
                    if let Some(d2) = dir2 {
                        geo_ui::axis_slot(ui, "pt_d2", "Direção 2", doc, me, d2, seed);
                        expr(ui, "Quantidade 2", count2, vars, "");
                        expr(ui, "Espaçamento 2", spacing2, vars, "mm");
                        ui.push_id("inv2", |ui| crate::inverter::botao_do_sinal(ui, spacing2, None));
                    }
                }
                PatternKind::Circular { axis, count, angle } => {
                    geo_ui::axis_slot(ui, "pt_ax", "Eixo", doc, me, axis, seed);
                    expr(ui, "Quantidade", count, vars, "");
                    expr(ui, "Ângulo total", angle, vars, "°");
                    if !crate::inverter::volta_inteira(angle) {
                        crate::inverter::botao_do_sinal(ui, angle, None);
                    }
                    ui.label(RichText::new(tr("360° distribui por igual; menos que isso põe a primeira e a última nas pontas do arco.")).weak().small());
                }
                PatternKind::Points { points, base } => {
                    geo_ui::point_slot(ui, "pt_base", "Ponto base", doc, me, base, seed);
                    geo_ui::points_list(ui, "pt_pts", doc, me, points, seed, 1);
                }
                PatternKind::Curve { curve, count, spacing, equal, follow, reverse } => {
                    geo_ui::curve_slot(ui, "pt_cv", "Curva", doc, me, curve, seed);
                    expr(ui, "Quantidade", count, vars, "");
                    ui.horizontal_wrapped(|ui| {
                        ui.radio_value(equal, false, tr("a cada distância"));
                        ui.radio_value(equal, true, tr("por igual na curva inteira"));
                    });
                    if !*equal {
                        expr(ui, "Espaçamento", spacing, vars, "mm");
                    }
                    crate::editor::check(ui, follow, "girar com a curva");
                    crate::inverter::botao(ui, reverse);
                    ui.label(RichText::new(tr("O original fica onde está e vale como preso ao começo da curva: cada cópia anda dele o que a curva anda.")).weak().small());
                }
            }
            sources_ui(ui, doc, idx, &mut p.sources);
            // B91: instâncias puladas, com X para restaurar
            section(ui, "Instâncias puladas");
            let mut volta = None;
            for (i, (a, b)) in p.skip.iter().enumerate() {
                ui.horizontal(|ui| {
                    let nome = if *b == 0 { format!("{}", a + 1) } else { format!("{} × {}", a + 1, b + 1) };
                    ui.label(format!("{} {}", tr("Instância"), nome));
                    if ui.small_button("✖").on_hover_text(tr("Restaurar esta instância")).clicked() {
                        volta = Some(i);
                    }
                });
            }
            if let Some(i) = volta {
                p.skip.remove(i);
            }
            if p.skip.is_empty() {
                ui.label(RichText::new(tr("Nenhuma. Clique no ponto de uma instância na prévia para pulá-la.")).weak().small());
            }
        }
        FeatureKind::Mirror(m) => {
            plane_combo(ui, "mi_pl", "Plano de simetria", doc, &mut m.plane, None, Some(crate::slots::plane()));
            sources_ui(ui, doc, idx, &mut m.sources);
        }
        FeatureKind::Scale(s) => {
            expr(ui, "Fator", &mut s.factor, vars, "×");
            geo_ui::point_slot(ui, "sc_c", "Centro", doc, me, &mut s.center, seed);
            ui.label(RichText::new(tr("Escala o corpo inteiro a partir do centro (1 = sem mudança).")).weak().small());
        }
        FeatureKind::Stiffener(st) => {
            sketch_pick(ui, "st_sk", "Linhas", doc, idx, &mut st.sketch);
            crate::plastico_ui::campo(ui, doc.plastico.as_ref(), "Espessura", &mut st.thickness, fenkra_core::regra_plastica::Grandeza::Nervura, vars, "mm");
            crate::editor::check(ui, &mut st.to_body, "até encontrar o corpo");
            if !st.to_body {
                expr(ui, "Profundidade", &mut st.depth, vars, "mm");
            }
            crate::inverter::botao(ui, &mut st.reverse);
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Lado da parede"));
                ui.radio_value(&mut st.side, 0, tr("dois lados"));
                ui.radio_value(&mut st.side, 1, tr("um lado"));
                ui.radio_value(&mut st.side, 2, tr("outro lado"));
            });
            ui.label(RichText::new(tr("Cada linha do sketch vira uma parede com a espessura, extrudada a partir do plano.")).weak().small());
        }
        FeatureKind::Thread(t) => {
            section(ui, "Rosca");
            ui.horizontal(|ui| {
                ui.add_sized([96., 18.], egui::Label::new(tr("Norma e tamanho")));
                egui::ComboBox::from_id_salt("th_spec").selected_text(&t.spec).width(crate::ui_ext::largura_lista(ui, 170.)).truncate().show_ui(ui, |ui| {
                    for std in fenkra_solidos::hardware::STANDARDS {
                        ui.label(RichText::new(std).weak().small());
                        for s in fenkra_solidos::hardware::threads_of(std) {
                            ui.selectable_value(&mut t.spec, s.name.to_string(), s.name);
                        }
                    }
                });
            });
            let mut end = t.end.clone().unwrap_or(Extent::Blind(t.length.clone()));
            crate::editor::extent_ui(ui, "th_end", &mut end, vars, &["Cego", "Passante", "Até plano", "Até a superfície"], doc, seed);
            if matches!(end, Extent::ThroughAll) {
                ui.label(RichText::new(tr("rosca em toda a face cilíndrica")).weak().small());
            }
            match end {
                Extent::Blind(l) => {
                    t.length = l;
                    t.end = None;
                }
                other => t.end = Some(other),
            }
            let opts = [
                ("furo_simples", "Cosmética", "Só a indicação (desenho e BOM)", !t.modeled),
                ("furo_roscado", "Modelada", "Sulco helicoidal real (mais pesado)", t.modeled),
            ];
            if let Some(i) = icon_choice(ui, &opts) {
                t.modeled = i == 1;
            }
            expr(ui, "Início", &mut t.start, vars, "mm");
            ui.label(RichText::new(tr("Distância da borda da face até onde a rosca começa; vazio começa na borda.")).weak().small());
            section(ui, "Face cilíndrica");
            let nome = crate::ref_nome::campo_face(doc, t.face_key.as_ref(), t.face);
            let antes = t.face;
            cu::do_modelo(ui, "face", "Face", Espera::Face, &mut t.face, [0.; 3], picked_faces, nome, crate::ref_nome::dica_face_em(antes));
            if t.face != antes {
                // face trocada: a chave antiga não vale; o próximo cálculo promove a nova
                t.face_key = None;
            }
            ui.label(RichText::new(tr("Clique na face do eixo (rosca externa) ou do furo (interna). O diâmetro da face deve ser o da rosca.")).weak().small());
        }
        FeatureKind::Combine(c) => {
            section(ui, "Operação");
            let opts = [
                ("op_adicionar", "Unir", "Junta os dois corpos", c.op == BoolOp::Add),
                ("op_remover", "Subtrair", "Tira o corpo ferramenta deste", c.op == BoolOp::Cut),
                ("op_intersecao", "Interseção", "Fica só o volume comum", c.op == BoolOp::Intersect),
            ];
            if let Some(i) = icon_choice(ui, &opts) {
                c.op = [BoolOp::Add, BoolOp::Cut, BoolOp::Intersect][i];
            }
            let corpos: Vec<(Id, String)> = doc.collectors.iter().map(|x| (x.id, x.name.clone())).collect();
            cu::um_de(ui, "cb_tool", "Corpo ferramenta", &mut c.tool, &corpos);
            crate::editor::check(ui, &mut c.keep_tool, "manter o corpo ferramenta visível");
            ui.label(RichText::new(tr("O resultado fica no coletor deste comando; o corpo ferramenta é o estado do outro coletor neste ponto da linha do tempo.")).weak().small());
        }
        FeatureKind::StructMember(m) => {
            crate::st_ui::member_panel(ui, doc, me, m, vars, seed);
        }
        FeatureKind::StructPlate(p) => {
            crate::st_placas_ui::placa_panel(ui, doc, me, p, vars, seed);
        }
        FeatureKind::StructLigacao(l) => crate::st_ligacao_ui::painel(ui, doc, l, picked_faces),
        FeatureKind::StructGusset(g) => {
            crate::st_placas_ui::reforco_panel(ui, doc, me, g, vars, seed);
        }
        FeatureKind::StructWeld(w) => {
            crate::st_solda_ui::solda_panel(ui, doc, me, w, vars, seed);
        }
        FeatureKind::SmWall(w) => {
            section(ui, "Parede base");
            let mut from_surf = w.surface.is_some();
            ui.horizontal_wrapped(|ui| {
                if ui.selectable_label(!from_surf, tr("de sketch")).clicked() {
                    from_surf = false;
                }
                if ui.selectable_label(from_surf, tr("de superfície")).clicked() {
                    from_surf = true;
                }
            });
            if from_surf != w.surface.is_some() {
                w.surface = from_surf.then(|| seed.surface.unwrap_or(SurfRef::Plane(PlaneRef::Origin(OriginPlane::XY))));
            }
            match &mut w.surface {
                Some(sf) => crate::geo_ui::surf_slot(ui, "smw_sup", "Superfície", doc, me, sf, seed),
                None => {
                    sketch_pick(ui, "smw_sk", "Perfil", doc, idx, &mut w.sketch);
                    expr(ui, "Afastamento do plano", &mut w.offset, vars, "mm");
                }
            }
            crate::inverter::botao(ui, &mut w.reverse);
            crate::editor::check(ui, &mut w.mid, "espessura dividida pelos dois lados");
            ui.label(RichText::new(tr("A espessura vem dos parâmetros da chapa (▭ Parâmetros).")).weak().small());
        }
        FeatureKind::SmFlange(fl) => {
            section(ui, "Parâmetros");
            crate::editor::expr_lim(ui, "Comprimento reto", &mut fl.length, vars, "mm", Some((0., f64::INFINITY)));
            crate::editor::expr_lim(ui, "Ângulo", &mut fl.angle, vars, "°", Some((0.01, 180.)));
            let mut own = fl.radius.is_some();
            ui.horizontal(|ui| {
                if crate::editor::check(ui, &mut own, "raio próprio (senão o da chapa)").changed() {
                    fl.radius = own.then(|| crate::chapa_unif_ui::raio_da_regra(doc));
                }
                // cadeado: a aba sobrescreve o raio do estilo da chapa (B283)
                if crate::chapa_estilo_ui::cadeado_comando(ui, doc, fl.radius.is_some()) {
                    fl.radius = None;
                }
            });
            if let Some(r) = &mut fl.radius {
                crate::editor::expr_lim(ui, "Raio interno", r, vars, "mm", Some((0.01, f64::INFINITY)));
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Lado do material"));
                for (k, n) in [(0u8, "dobra por fora"), (1, "material por fora"), (2, "material por dentro")] {
                    ui.selectable_value(&mut fl.side, k, tr(n));
                }
            });
            crate::inverter::botao(ui, &mut fl.flip);
            // B601: opção rara, recolhida; abre sozinha quando a aba já a usa
            let usado = fl.miter || [&fl.off1, &fl.off2].iter().any(|v| !matches!(v.trim(), "" | "0"));
            egui::CollapsingHeader::new(tr("Avançado")).id_salt("aba_avancado").default_open(usado).show(ui, |ui| {
                // os recuos só valem na aba de aresta: no laço a extensão lateral faz esse papel
                expr(ui, "Recuo início", &mut fl.off1, vars, "mm");
                expr(ui, "Recuo fim", &mut fl.off2, vars, "mm");
                crate::editor::check(ui, &mut fl.miter, "pontas em meia-esquadria (45°) para a aba vizinha");
                crate::editor::check(ui, &mut fl.min_gap, "recuo mínimo para aba vizinha (0,0001)").on_hover_text(tr("abas em arestas vizinhas sem recuo: planifica sem sobrepor"));
                let mut rel = fl.relief.is_some();
                ui.horizontal(|ui| {
                    if crate::editor::check(ui, &mut rel, "alívio de canto nas pontas recuadas").changed() {
                        fl.relief = rel.then(|| "2".to_string());
                    }
                    // cadeado: alívio próprio da aba no lugar do alívio padrão do estilo (B283)
                    if crate::chapa_estilo_ui::cadeado_comando(ui, doc, fl.relief.is_some()) {
                        fl.relief = None;
                    }
                });
                if let Some(w) = &mut fl.relief {
                    expr(ui, "Largura do alívio", w, vars, "mm");
                    ui.horizontal_wrapped(|ui| {
                        ui.label(tr("Tipo"));
                        for (k, n) in [(0u8, "retangular"), (1, "redondo"), (2, "rasgo")] {
                            ui.selectable_value(&mut fl.relief_kind, k, tr(n));
                        }
                    });
                }
            });
        }
        FeatureKind::SmFlangeLoop(lp) => crate::chapa_laco_ui::painel(ui, doc, lp, vars),
        FeatureKind::SmHem(h) => {
            section(ui, "Bainha");
            edge_line(ui, doc, &mut h.edge, h.edge_key.as_ref());
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Tipo"));
                for (k, n) in [(0u8, "fechada/aberta"), (1, "gota"), (2, "enrolada")] {
                    ui.selectable_value(&mut h.kind, k, tr(n));
                }
            });
            expr(ui, "Comprimento", &mut h.length, vars, "mm");
            expr(ui, "Folga interna", &mut h.gap, vars, "mm");
            ui.label(RichText::new(tr(match h.kind {
                1 => "Gota: passa de 180° e fecha a ponta contra a chapa (raio = folga ÷ 2).",
                2 => "Enrolada: três quartos de volta (raio = folga ÷ 2).",
                _ => "Folga 0 = bainha esmagada; maior que 0 = aberta/circular.",
            })).weak().small());
            crate::inverter::botao(ui, &mut h.flip);
        }
        FeatureKind::SmJoggle(j) => {
            section(ui, "Desvio em Z");
            let mut by_plane = j.plane.is_some();
            ui.horizontal_wrapped(|ui| {
                if ui.selectable_label(!by_plane, tr("por dois pontos")).clicked() {
                    by_plane = false;
                }
                if ui.selectable_label(by_plane, tr("por plano")).clicked() {
                    by_plane = true;
                }
            });
            if by_plane != j.plane.is_some() {
                j.plane = by_plane.then(|| seed.planes.last().copied().unwrap_or(PlaneRef::Origin(OriginPlane::YZ)));
            }
            campo_linha(ui, doc, me, &mut j.a, &mut j.b);
            ui.label(RichText::new(tr("Clique na face fixa e desenhe a linha na face, direto no 3D: o lado oposto ao da face fixa desce.")).weak().small());
            if let Some(p) = &mut j.plane {
                crate::editor::plane_combo(ui, "jog_plano", "Plano", doc, p, Some(me), None);
                ui.label(RichText::new(tr("A linha é a interseção do plano com a face (o primeiro ponto marca a face).")).weak().small());
            }
            expr(ui, "Desvio", &mut j.depth, vars, "mm");
            let mut by_angle = j.angle.is_some();
            if crate::editor::check(ui, &mut by_angle, "rampa pelo ângulo").changed() {
                j.angle = by_angle.then(|| "45".to_string());
            }
            match &mut j.angle {
                Some(a) => expr(ui, "Ângulo da rampa", a, vars, "°"),
                None => expr(ui, "Rampa", &mut j.run, vars, "mm"),
            }
            crate::editor::check(ui, &mut j.keep_length, "compensação: manter o comprimento desenvolvido");
            crate::inverter::botao(ui, &mut j.flip);
        }
        FeatureKind::SmBend(b) => {
            section(ui, "Dobra por linha");
            let mut from_sketch = b.sketch.is_some();
            if crate::editor::check(ui, &mut from_sketch, "linha de esboço, aresta, curva ou interseção").changed() {
                b.sketch = from_sketch.then_some(crate::slots::UNSET_SKETCH);
            }
            match &mut b.sketch {
                Some(sid) => {
                    sketch_pick(ui, "smb_sk", "Linha", doc, idx, sid);
                    ui.label(RichText::new(tr("Cada reta do sketch vira uma dobra; as linhas precisam ser paralelas. Uma curva sozinha levanta uma parede ao longo dela.")).weak().small());
                }
                None => {
                    campo_linha(ui, doc, me, &mut b.a, &mut b.b);
                    ui.label(RichText::new(tr("Clique na face fixa e desenhe a linha na face, direto no 3D: o lado oposto ao da face fixa gira.")).weak().small());
                }
            }
            ui.horizontal(|ui| {
                ui.add_sized([96., 18.], egui::Label::new(tr("A linha marca")));
                egui::ComboBox::from_id_salt("smb_pos").selected_text(tr(fenkra_core::SM_BEND_POSITIONS[b.position.min(3) as usize])).width(crate::ui_ext::largura_lista(ui, 170.)).truncate().show_ui(ui, |ui| {
                    for (i, n) in fenkra_core::SM_BEND_POSITIONS.iter().enumerate() {
                        ui.selectable_value(&mut b.position, i as u8, tr(n));
                    }
                });
            });
            expr(ui, "Ângulo", &mut b.angle, vars, "°");
            let mut own = b.radius.is_some();
            if crate::editor::check(ui, &mut own, "raio próprio (senão o da chapa)").changed() {
                b.radius = own.then(|| crate::chapa_unif_ui::raio_da_regra(doc));
            }
            if let Some(r) = &mut b.radius {
                expr(ui, "Raio interno", r, vars, "mm");
            }
            crate::inverter::botao_com_rotulo(ui, "Lado que se move", &mut b.flip);
            crate::inverter::botao_com_rotulo(ui, "Lado da dobra", &mut b.down);
            let mut cega = b.cega.is_some();
            if crate::editor::check(ui, &mut cega, "dobra cega (só a faixa entre as pontas da linha gira)").changed() {
                b.cega = cega.then(|| fenkra_core::DobraCega { relief: String::new() });
            }
            if let Some(c) = &mut b.cega {
                expr(ui, "Furo de alívio", &mut c.relief, vars, "mm");
                ui.label(RichText::new(tr("Vazio usa o mínimo aeronáutico: o maior entre 3 mm e 2 × espessura + raio. Um furo menor sobe a esse mínimo.")).weak().small());
            }
            ui.label(RichText::new(tr("O comprimento desenvolvido vem do fator K do raio da dobra. Na planificada a dobra é desfeita e a linha de dobra aparece no mapa.")).weak().small());
        }
        FeatureKind::SmCone(c) => {
            section(ui, "Dobra cônica");
            expr(ui, "Raio da boca menor", &mut c.r1, vars, "mm");
            expr(ui, "Raio da boca maior", &mut c.r2, vars, "mm");
            expr(ui, "Altura do tronco", &mut c.height, vars, "mm");
            ui.horizontal(|ui| {
                ui.add_sized([96., 18.], egui::Label::new(tr("Centro da boca menor")));
                for v in &mut c.center {
                    ui.add(crate::ui_ext::dv(v).speed(0.5).suffix(" mm"));
                }
            });
            let mut own = c.k.is_some();
            if crate::editor::check(ui, &mut own, "fator K próprio (senão o da chapa)").changed() {
                c.k = own.then(|| "0.5".to_string());
            }
            if let Some(k) = &mut c.k {
                expr(ui, "Fator K", k, vars, "");
            }
            ui.label(RichText::new(tr("Os raios são internos; a espessura vem da chapa. O eixo do cone é o Z. Planificada, o tronco vira um setor de coroa: a geratriz mantém o comprimento e o arco abre 2π·sen α.")).weak().small());
            ui.label(RichText::new(tr("Com fator K diferente de 0,5 o volume plano difere um pouco do dobrado; o comando avisa o quanto.")).weak().small());
        }
        FeatureKind::SmLouver(l) => {
            section(ui, "Veneziana");
            campo_linha(ui, doc, me, &mut l.a, &mut l.b);
            ui.label(RichText::new(tr("Clique na face fixa e desenhe a linha na face, direto no 3D: a rampa sai do lado oposto ao da face fixa.")).weak().small());
            expr(ui, "Largura da rampa", &mut l.width, vars, "mm");
            expr(ui, "Altura da abertura", &mut l.height, vars, "mm");
            crate::inverter::botao_com_rotulo(ui, "Lado da rampa", &mut l.flip);
            crate::inverter::botao_com_rotulo(ui, "Lado da chapa", &mut l.down);
        }
        FeatureKind::SmStamp(s) => {
            section(ui, "Estampo");
            egui::ComboBox::from_id_salt("sms_tipo").selected_text(tr(fenkra_core::SM_STAMP_KINDS[s.kind.min(4) as usize])).width(crate::ui_ext::largura_lista(ui, 220.)).truncate().show_ui(ui, |ui| {
                for (k, n) in fenkra_core::SM_STAMP_KINDS.iter().enumerate() {
                    ui.selectable_value(&mut s.kind, k as u8, tr(n));
                }
            });
            if s.kind == 4 {
                let corpos: Vec<(Id, String)> = doc.collectors.iter().filter(|c| c.id != me).map(|c| (c.id, c.name.clone())).collect();
                let vazio = Id(u64::MAX);
                let mut punch = s.punch.unwrap_or(vazio);
                cu::um_de(ui, "sms_puncao", "Punção", &mut punch, &corpos);
                s.punch = (punch != vazio).then_some(punch);
                ui.label(RichText::new(tr("O corpo do punção (em outro coletor) encostado na face: a chapa toma a forma dele, com a espessura.")).weak().small());
            } else {
                let what = match s.kind {
                    1 => "Curvas",
                    0 => "Perfil",
                    _ => "Pontos",
                };
                sketch_pick(ui, "sms_sk", what, doc, idx, &mut s.sketch);
            }
            expr(ui, if s.kind == 3 { "Aba do reforço" } else { "Profundidade" }, &mut s.depth, vars, "mm");
            if matches!(s.kind, 1..=3) {
                if s.width.trim().is_empty() {
                    s.width = "0".into();
                }
                expr(ui, if s.kind == 2 { "Diâmetro" } else { "Largura" }, &mut s.width, vars, "mm");
                ui.label(RichText::new(tr("0 = proporcional à espessura")).weak().small());
            }
            if s.kind <= 2 {
                crate::inverter::botao(ui, &mut s.flip);
            }
            ui.label(RichText::new(tr(match s.kind {
                1 => "Nervura: seção trapezoidal varrida ao longo das linhas/curvas do sketch na face.",
                2 => "Circular: tronco de cone em cada ponto do sketch.",
                3 => "Reforço: nervura triangular no canto interno da dobra mais perto de cada ponto.",
                4 => "Punção e matriz: a forma do corpo escolhido.",
                _ => "Desenhe o perfil num sketch no plano da face da chapa.",
            })).weak().small());
        }
        FeatureKind::SmFlangedHole(h) => {
            section(ui, "Furo flangeado");
            let by_points = crate::slots::is_unset(h.sketch) || !h.points.is_empty();
            if by_points {
                let nome = |p: &[f64; 3]| crate::ref_nome::campo_face_no_ponto(doc, *p);
                cu::pontos(ui, "faces", "Centros nas faces", &mut h.points, &[], &nome);
            } else {
                sketch_pick(ui, "smf_sk", "Centros", doc, idx, &mut h.sketch);
            }
            if crate::chapa_alivio_ui::painel(ui, h, vars) {
                crate::inverter::botao(ui, &mut h.flip);
                return true;
            }
            // tabela de série + linhas cadastradas pelo usuário
            let user = user_holes();
            let cur = if h.standard.is_empty() { tr("medidas à mão").to_string() } else { h.standard.clone() };
            egui::ComboBox::from_id_salt("smf_tab").selected_text(cur).width(crate::ui_ext::largura_lista(ui, 160.)).truncate().show_ui(ui, |ui| {
                ui.selectable_value(&mut h.standard, String::new(), tr("medidas à mão"));
                for r in fenkra_core::FLANGED_HOLES {
                    ui.selectable_value(&mut h.standard, r.0.to_string(), format!("{} — Ø{} × {}", r.0, crate::app::fmt(r.1), crate::app::fmt(r.2)));
                }
                for (n, d, t) in &user {
                    if ui.selectable_label(false, format!("★ {n} — Ø{} × {}", crate::app::fmt(*d), crate::app::fmt(*t))).clicked() {
                        h.standard = String::new();
                        h.diameter = crate::app::fmt(*d);
                        h.height = crate::app::fmt(*t);
                    }
                }
            });
            if h.standard.is_empty() {
                expr(ui, "Diâmetro", &mut h.diameter, vars, "mm");
                expr(ui, "Altura do colar", &mut h.height, vars, "mm");
                ui.horizontal(|ui| {
                    let key = egui::Id::unique("smf_nome_novo");
                    let mut name: String = ui.ctx().data(|m| m.get_temp(key)).unwrap_or_default();
                    ui.add(egui::TextEdit::singleline(&mut name).desired_width(90.).hint_text(tr("nome")));
                    if ui.add_enabled(!name.trim().is_empty(), egui::Button::new(tr("＋ Cadastrar na tabela"))).clicked() {
                        let d = fenkra_core::expr::eval_str(&h.diameter, vars).unwrap_or(0.);
                        let t = fenkra_core::expr::eval_str(&h.height, vars).unwrap_or(0.);
                        add_user_hole(name.trim(), d, t);
                        name.clear();
                    }
                    ui.ctx().data_mut(|m| m.insert_temp(key, name));
                });
            }
            crate::inverter::botao(ui, &mut h.flip);
        }
        FeatureKind::SmCut(c) => {
            section(ui, "Recorte na chapa");
            sketch_pick(ui, "smc_sk", "Perfil", doc, idx, &mut c.sketch);
            ui.horizontal_wrapped(|ui| {
                for (k, n) in [(0u8, "normal"), (1, "com saída"), (2, "flangeado"), (crate::chapa_painel_ui::PASSAGEM, "passagem de reforçador")] {
                    ui.selectable_value(&mut c.mode, k, tr(n));
                }
            });
            crate::chapa_painel_ui::acerta_modo(c);
            if c.passagem.is_some() {
                crate::chapa_painel_ui::passagem(ui, c, vars);
                expr(ui, "Folga (offset)", &mut c.offset, vars, "mm");
                return true;
            }
            expr(ui, "Folga (offset)", &mut c.offset, vars, "mm");
            match c.mode {
                1 => expr(ui, "Ângulo de saída", &mut c.draft, vars, "°"),
                2 => expr(ui, "Altura do colar", &mut c.height, vars, "mm"),
                _ => {}
            }
            crate::inverter::botao(ui, &mut c.flip);
            ui.horizontal_wrapped(|ui| {
                for (normal, n, tip) in [
                    (false, "através da dobra", "O contorno desenhado num estado (dobrado ou planificado) é levado ao outro, inclusive pelo raio da dobra."),
                    (true, "normal à face", "O contorno corta reto a partir do plano do sketch, sem acompanhar a chapa pelas dobras."),
                ] {
                    ui.selectable_value(&mut c.normal_face, normal, tr(n)).on_hover_text(tr(tip));
                }
            });
            ui.label(RichText::new(tr("Desenhe o perfil num sketch na face da chapa. Vale no dobrado e no planificado.")).weak().small());
        }
        FeatureKind::SmProfileFlange(p) => {
            section(ui, "Parâmetros");
            crate::editor::expr_lim(ui, "Comprimento lado 1", &mut p.l1, vars, "mm", Some((0., f64::INFINITY)));
            crate::editor::expr_lim(ui, "Comprimento lado 2", &mut p.l2, vars, "mm", Some((0., f64::INFINITY)));
            let mut own = p.radius.is_some();
            if crate::editor::check(ui, &mut own, "raio próprio nos cantos (senão o da chapa)").changed() {
                p.radius = own.then(|| crate::chapa_unif_ui::raio_da_regra(doc));
            }
            if let Some(r) = &mut p.radius {
                crate::editor::expr_lim(ui, "Raio interno", r, vars, "mm", Some((0.01, f64::INFINITY)));
            }
            crate::inverter::botao(ui, &mut p.flip);
            ui.label(RichText::new(tr("Desenhe a cadeia aberta (linhas e arcos) num plano que corta a aresta; os cantos ganham o raio de dobra.")).weak().small());
        }
        FeatureKind::SmCurveFlange(cf) => {
            section(ui, "Parâmetros");
            crate::editor::expr_lim(ui, "Comprimento", &mut cf.length, vars, "mm", Some((0., f64::INFINITY)));
            if cf.angle.trim().is_empty() {
                cf.angle = "90".into();
            }
            crate::editor::expr_lim(ui, "Ângulo", &mut cf.angle, vars, "°", Some((0.01, 180.)));
            let mut own = cf.radius.is_some();
            if crate::editor::check(ui, &mut own, "raio próprio (senão o da chapa)").changed() {
                cf.radius = own.then(|| crate::chapa_unif_ui::raio_da_regra(doc));
            }
            if let Some(r) = &mut cf.radius {
                crate::editor::expr_lim(ui, "Raio interno", r, vars, "mm", Some((0.01, f64::INFINITY)));
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Lado do material"));
                for (k, n, tip) in [
                    (0u8, "dobra por fora", "a dobra começa na aresta (a aba acrescenta material)"),
                    (1, "material por fora", "a face interna da aba fica alinhada à aresta"),
                    (2, "material por dentro", "a face externa da aba fica alinhada à aresta (o tamanho da peça não muda)"),
                ] {
                    ui.selectable_value(&mut cf.side, k, tr(n)).on_hover_text(tr(tip));
                }
            });
            crate::inverter::botao(ui, &mut cf.flip);
            ui.label(RichText::new(tr("A aba segue a aresta e as que continuam tangentes (reta e curva juntas), com o raio de dobra; planifica pelo comprimento desenvolvido.")).weak().small());
            crate::chapa_deformacao::opcao(ui);
        }
        FeatureKind::SmSurfFlange(sf) => {
            section(ui, "Parâmetros");
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Tipo"));
                for (k, n, tip) in [
                    (0u8, "Exato", "a aba se apoia no suporte escolhido; a linha de dobra (OML) é a interseção do suporte com o plano da web"),
                    (1, "Aproximação", "o suporte é trocado pelo plano tangente no meio da OML: linha de dobra reta, aba plana (bom para suportes curvos)"),
                    (2, "Ângulo", "a OML vem do suporte, mas a aba sobe com um ângulo constante dado a partir da web"),
                ] {
                    ui.selectable_value(&mut sf.mode, k, tr(n)).on_hover_text(tr(tip));
                }
            });
            // o ângulo só vale no tipo Ângulo: nos outros o suporte decide
            if sf.mode == 2 {
                if sf.angle.trim().is_empty() {
                    sf.angle = "90".into();
                }
                crate::editor::expr_lim(ui, "Ângulo", &mut sf.angle, vars, "°", Some((0.01, 180.)));
            }
            crate::editor::expr_lim(ui, "Comprimento reto", &mut sf.length, vars, "mm", Some((0., f64::INFINITY)));
            let mut own = sf.radius.is_some();
            if crate::editor::check(ui, &mut own, "raio próprio (senão o da chapa)").changed() {
                sf.radius = own.then(|| crate::chapa_unif_ui::raio_da_regra(doc));
            }
            if let Some(r) = &mut sf.radius {
                crate::editor::expr_lim(ui, "Raio interno", r, vars, "mm", Some((0.01, f64::INFINITY)));
            }
            // B563: a mesma posição do material das abas de aresta, com os mesmos nomes; aqui a
            // "aresta" é a linha de dobra (OML) do suporte
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Lado do material"));
                for (k, n, tip) in [
                    (0u8, "dobra por fora", "a dobra começa na superfície (começo do raio)"),
                    (1, "material por fora", "a face interna da aba fica sobre a superfície"),
                    (2, "material por dentro", "a face externa da aba fica sobre a superfície"),
                ] {
                    ui.selectable_value(&mut sf.side, k, tr(n)).on_hover_text(tr(tip));
                }
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Direção da aba")).weak().small());
                crate::inverter::botao(ui, &mut sf.flip);
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Lado da superfície")).weak().small()).on_hover_text(tr("Troca o lado da superfície em que a chapa fica: a web é relimitada do outro lado e a aba sobe do outro lado do suporte."));
                crate::inverter::botao(ui, &mut sf.inv_lado);
            });
            crate::chapa_aba_limites_ui::painel(ui, doc, me, &mut sf.limites, vars, seed);
            let help = match sf.mode {
                1 => "Aproximação: suporte trocado pelo plano tangente no meio da OML (dobra reta).",
                2 => "Ângulo: linha de dobra no suporte, aba com o ângulo dado a partir da web.",
                _ => "Exato: a aba se apoia no suporte escolhido. A linha de dobra (OML) é a interseção do suporte com o plano da web.",
            };
            ui.label(RichText::new(tr(help)).weak().small());
            crate::chapa_deformacao::opcao(ui);
            section(ui, "Avançado");
            crate::editor::check(ui, &mut sf.keep_base, "não relimitar a web pelo suporte");
        }
        FeatureKind::SmArcSlot(sl) => {
            section(ui, "Rasgo circular");
            let nome = ancora(doc, me, "center", sl.center);
            let dica = tr("clique na face para trocar").to_string();
            cu::do_modelo(ui, "face", "Centro", Espera::Face, &mut sl.center, [0.; 3], &[], nome, dica);
            expr(ui, "Raio do arco", &mut sl.radius, vars, "mm");
            expr(ui, "Largura", &mut sl.width, vars, "mm");
            expr(ui, "Ângulo inicial", &mut sl.start, vars, "°");
            expr(ui, "Varredura", &mut sl.sweep, vars, "°");
            ui.label(RichText::new(tr("Rasgo em arco com pontas redondas, atravessando a chapa; vale dobrado e planificado.")).weak().small());
        }
        FeatureKind::SmCornerRelief(cr) => {
            section(ui, "Alívio de canto");
            let nome = crate::ref_nome::campo_vertice(doc, cr.at);
            let dica = format!("{}\n{}: {}", tr("clique outro vértice/face para trocar"), tr("Ponto de referência"), crate::app::p3(cr.at, 1));
            cu::do_modelo(ui, "face", "Vértice do canto", Espera::Ponto, &mut cr.at, [0.; 3], &[], nome, dica);
            ui.horizontal_wrapped(|ui| {
                for (k, n) in [(0u8, "redondo"), (1, "quadrado"), (2, "gota"), (3, "aeronáutico"), (4, "rasgo")] {
                    ui.selectable_value(&mut cr.kind, k, tr(n));
                }
            });
            expr(ui, "Tamanho", &mut cr.size, vars, "mm");
        }
        FeatureKind::SmCornerClose(cc) => crate::chapa_canto_ui::painel(ui, doc, cc, vars),
        FeatureKind::SmLoftFlange(lf) => crate::chapa_b35_ui::painel_perfis(ui, doc, idx, lf),
        FeatureKind::SmUnfoldPartial(u) => crate::chapa_b35_ui::painel_desdobra(ui, doc, idx, u),
        FeatureKind::SmConvert(c) => crate::chapa_b35_ui::painel_converte(ui, doc, me, c, vars),
        FeatureKind::MoveBody(m) => {
            section(ui, "Mover o corpo");
            let cur = match m.xf {
                BodyXf::Translate { .. } => 0,
                BodyXf::Rotate { .. } => 1,
                BodyXf::Symmetry { .. } => 2,
                BodyXf::Affinity { .. } => 3,
            };
            let opts = [
                ("xf_mover", "Translação", "Move o corpo ao longo de uma direção", cur == 0),
                ("xf_girar", "Rotação", "Gira o corpo em torno de um eixo", cur == 1),
                ("xf_simetria", "Simetria", "Espelha o corpo (o original deixa a posição antiga)", cur == 2),
                ("xf_afinidade", "Afinidade", "Escala diferente em X, Y e Z", cur == 3),
            ];
            if let Some(i) = icon_choice(ui, &opts) {
                if i != cur {
                    m.xf = default_move(i);
                }
            }
            match &mut m.xf {
                BodyXf::Translate { dir, dist } => {
                    geo_ui::axis_slot(ui, "mv_d", "Direção", doc, me, dir, seed);
                    expr(ui, "Distância", dist, vars, "mm");
                    crate::inverter::botao_do_sinal(ui, dist, None);
                }
                BodyXf::Rotate { axis, angle } => {
                    geo_ui::axis_slot(ui, "mv_a", "Eixo", doc, me, axis, seed);
                    expr(ui, "Ângulo", angle, vars, "°");
                    crate::inverter::botao_do_sinal(ui, angle, None);
                }
                BodyXf::Symmetry { plane } => {
                    plane_combo(ui, "mv_pl", "Plano", doc, plane, None, Some(crate::slots::plane()));
                    ui.label(RichText::new(tr("Para manter o original e criar a cópia, use Espelho.")).weak().small());
                }
                BodyXf::Affinity { plane, fx, fy, fz } => {
                    plane_combo(ui, "mv_af", "Plano", doc, plane, None, Some(crate::slots::plane()));
                    expr(ui, "Fator X", fx, vars, "×");
                    expr(ui, "Fator Y", fy, vars, "×");
                    expr(ui, "Fator Z (normal)", fz, vars, "×");
                    ui.label(RichText::new(tr("Eixos do plano escolhido: X do plano, Y e a normal. As faces viram superfícies livres.")).weak().small());
                }
            }
        }
        FeatureKind::SplitBody(sp) => {
            section(ui, "Dividir o corpo");
            geo_ui::surf_slot(ui, "hb_s", "Superfície", doc, me, &mut sp.surface, seed);
            // o widget padrão no campo da seta do 3D (`inverter::alternar_feature` troca o mesmo `flip`)
            let mut fica = sp.flip;
            if crate::inverter::botao(ui, &mut fica) {
                sp.flip = fica;
            }
            crate::sup3d::dica_de_lado(ui);
            ui.label(RichText::new(tr("Face do corpo é estendida para cortar a peça inteira; superfícies de referência cortam como estão.")).weak().small());
        }
        // pendências das ondas 1 e 2 (ADR 0107): mesmas seções e nomes da Espessura (Espessura com o
        // "⇄ Inverter direção" padrão, Operação), mais os lados e a direção que só a superfície tem
        FeatureKind::ThickSurface(t) => {
            section(ui, "Superfície");
            geo_ui::surf_slot(ui, "hb_s", "Superfície", doc, me, &mut t.surface, seed);
            section(ui, "Espessura");
            engrossar_lados(ui, t, vars);
            engrossar_direcao(ui, doc, me, t, seed);
            hyb_op(ui, &mut t.op);
        }
        FeatureKind::CloseSurface(c) => {
            section(ui, "Fechar superfície");
            geo_ui::surf_slot(ui, "hb_s", "Superfície", doc, me, &mut c.surface, seed);
            expr(ui, "Tolerância", &mut c.tol, vars, "mm");
            ui.label(RichText::new(tr("Costura (Stitch) as faces e tampa as bordas fechadas; o casco vira sólido.")).weak().small());
            hyb_op(ui, &mut c.op);
        }
        FeatureKind::SewSurface(sw) => {
            section(ui, "Costurar no corpo");
            geo_ui::surf_slot(ui, "hb_s", "Superfície", doc, me, &mut sw.surface, seed);
            let opts = [
                ("op_unir", "Acrescentar", "O volume entre a superfície e o corpo entra no corpo", !sw.remove),
                ("op_remover", "Remover", "Corta o corpo pela superfície e tira o lado escolhido", sw.remove),
            ];
            if let Some(i) = icon_choice(ui, &opts) {
                sw.remove = i == 1;
            }
            if sw.remove {
                let mut fica = sw.flip;
                if crate::inverter::botao(ui, &mut fica) {
                    sw.flip = fica;
                }
                crate::sup3d::dica_de_lado(ui);
            }
        }
        FeatureKind::BoundaryFill(bf) => {
            section(ui, "Preencher fronteiras");
            geo_ui::surfs_list(ui, "hb_bf", doc, me, &mut bf.tools, seed);
            cu::pontos(ui, "bf_celulas", "Células excluídas", &mut bf.exclude, &[], &|_: &[f64; 3]| tr("Célula").to_string());
            let pick = seed.points.iter().find_map(|p| match p {
                PointRef::Fixed(q) => Some(*q),
                _ => None,
            });
            if ui.add_enabled(pick.is_some(), egui::Button::new(tr("+ excluir célula no ponto selecionado"))).clicked() {
                bf.exclude.push(pick.unwrap());
            }
            ui.label(RichText::new(tr("Todas as células fechadas entram; para tirar uma, selecione um vértice/ponto dentro dela.")).weak().small());
            hyb_op(ui, &mut bf.op);
        }
        FeatureKind::MeshOp(m) => crate::malha_ui::painel(ui, doc, me, m, vars),
        FeatureKind::MeshImport(m) if m.corpo => crate::malha_ui::painel_importar(ui, doc, me, m),
        FeatureKind::MeshImport(m) => {
            section(ui, "Malha → B-rep");
            ui.label(RichText::new(&m.path).small());
            if ui.button(tr("📂 Trocar arquivo…")).clicked() {
                if let Some(p) = crate::dialogo_dono::novo().add_filter("Malha", &["stl", "obj"]).pick_file() {
                    m.path = p.to_string_lossy().into();
                }
            }
            crate::editor::check(ui, &mut m.solid, "fechar em sólido quando a malha for fechada");
            ui.label(RichText::new(tr("Cada triângulo vira uma face plana; malhas grandes ficam pesadas (máx. 200 mil triângulos).")).weak().small());
        }
        FeatureKind::Plastico(p) => crate::plastico_rec_ui::painel(ui, doc, idx, p, vars),
        FeatureKind::Molde(m) => crate::molde_ui::painel(ui, doc, m, vars),
        FeatureKind::LinkedBody(_) => {
            section(ui, "Corpo ligado");
            ui.label(RichText::new(tr("Cópia do corpo de outra peça (link). Nas peças geradas da estrutura o link é congelado: para atualizar, gere a montagem de novo na bancada Estrutural.")).weak().small());
        }
        _ => return false,
    }
    true
}

/// B536: modo dos lados do engrossar, tirado das espessuras: 0 um lado, 1 dois lados, 2 simétrico.
pub(crate) fn modo_dos_lados(t: &ThickSurface) -> usize {
    let z = crate::sup3d::zerado;
    if t.simetrico {
        2
    } else if z(&t.t1) || z(&t.t2) {
        0
    } else {
        1
    }
}

/// Metade ou soma de expressões: número vira número, expressão vira fórmula.
fn combina(a: &str, b: Option<&str>) -> String {
    let n = |x: &str| x.trim().replace(',', ".").parse::<f64>().ok();
    match b {
        None => n(a).map(|v| crate::app::fmt(v / 2.)).unwrap_or_else(|| format!("({a})/2")),
        Some(b) => match (n(a), n(b)) {
            (Some(x), Some(y)) => crate::app::fmt(x + y),
            _ => format!("{a} + {b}"),
        },
    }
}

/// B536: troca o modo dos lados mantendo a espessura que a pessoa já tinha: um lado fica com o lado
/// preenchido (ou a total do simétrico), dois lados repete a espessura no lado vazio (ou divide a total)
/// e o simétrico soma os dois lados na total.
pub(crate) fn mudar_lados(t: &mut ThickSurface, modo: usize) {
    let z = crate::sup3d::zerado;
    match modo {
        0 => {
            if t.simetrico || !z(&t.t1) {
                t.t2 = "0".into();
            }
            t.simetrico = false;
        }
        1 => {
            if t.simetrico {
                t.t1 = combina(&t.t1, None);
                t.t2 = t.t1.clone();
            } else if z(&t.t1) {
                t.t1 = t.t2.clone();
            } else if z(&t.t2) {
                t.t2 = t.t1.clone();
            }
            t.simetrico = false;
        }
        _ => {
            if !t.simetrico {
                t.t1 = if z(&t.t1) { t.t2.clone() } else if z(&t.t2) { t.t1.clone() } else { combina(&t.t1, Some(&t.t2)) };
                t.t2 = "0".into();
            }
            t.simetrico = true;
        }
    }
}

/// B536: um lado, dois lados ou simétrico, e as espessuras de cada modo.
fn engrossar_lados(ui: &mut egui::Ui, t: &mut ThickSurface, vars: &Vars) {
    let modo = modo_dos_lados(t);
    let opts = [
        ("ext_cego", "Um lado", "A espessura cresce para um lado só; a seta do 3D troca o lado", modo == 0),
        ("ext_dois_sentidos", "Dois lados", "Uma espessura para cada lado da superfície", modo == 1),
        ("ext_simetrico", "Simétrico", "A espessura total se divide ao meio, metade para cada lado", modo == 2),
    ];
    if let Some(i) = icon_choice(ui, &opts).filter(|i| *i != modo) {
        mudar_lados(t, i);
    }
    match modo_dos_lados(t) {
        0 => {
            let lado2 = crate::sup3d::zerado(&t.t1) && !crate::sup3d::zerado(&t.t2);
            expr(ui, "Espessura", if lado2 { &mut t.t2 } else { &mut t.t1 }, vars, "mm");
            inverter_engrossar(ui, t);
            crate::sup3d::dica_de_lado(ui);
        }
        1 => {
            expr(ui, "Espessura 1", &mut t.t1, vars, "mm");
            expr(ui, "Espessura 2", &mut t.t2, vars, "mm");
            inverter_engrossar(ui, t);
            ui.label(RichText::new(tr("1 = lado da seta (normal ou direção); 2 = lado oposto. A seta troca os dois.")).weak().small());
        }
        _ => {
            expr(ui, "Espessura total", &mut t.t1, vars, "mm");
            ui.label(RichText::new(tr("Metade para cada lado da superfície.")).weak().small());
        }
    }
}

/// B536: direção do engrossar: a normal da superfície, um eixo/linha/aresta ou a normal de um plano.
fn engrossar_direcao(ui: &mut egui::Ui, doc: &Document, me: Id, t: &mut ThickSurface, seed: &Seed) {
    section(ui, "Direção");
    let atual = match t.dir {
        None => 0,
        Some(DirecaoEspessura::Eixo(_)) => 1,
        Some(DirecaoEspessura::Plano(_)) => 2,
    };
    let opts = [
        ("linha_normal", "Normal", "A espessura segue a normal da superfície em cada ponto", atual == 0),
        ("linha_eixo", "Eixo ou aresta", "A superfície anda paralela a um eixo, linha ou aresta", atual == 1),
        ("plano_ponto_normal", "Normal do plano", "A superfície anda na direção normal de um plano", atual == 2),
    ];
    if let Some(i) = icon_choice(ui, &opts).filter(|i| *i != atual) {
        t.dir = match i {
            0 => None,
            1 => Some(DirecaoEspessura::Eixo(seed.curves.last().map(geo_ui::axis_of).unwrap_or(AxisRef::Origin(OriginAxis::Z)))),
            _ => Some(DirecaoEspessura::Plano(seed.planes.last().copied().unwrap_or(PlaneRef::Origin(OriginPlane::XY)))),
        };
    }
    match &mut t.dir {
        Some(DirecaoEspessura::Eixo(a)) => geo_ui::axis_slot(ui, "hb_d", "Direção", doc, me, a, seed),
        Some(DirecaoEspessura::Plano(p)) => geo_ui::plane_slot(ui, "hb_p", "Plano", doc, me, p, seed),
        None => {}
    }
    if t.dir.is_some() {
        ui.label(RichText::new(tr("As paredes das bordas saem paralelas à direção: com o eixo Z, paredes verticais.")).weak().small());
    }
}

/// ADR 0107: as opções de operação de todo comando que gera sólido, com os mesmos ícones e textos da
/// extrusão (`editor::op_combo`): Adicionar, Remover, Interseção.
pub(crate) const OPERACOES: [(&str, &str, &str); 3] = [("op_adicionar", "Adicionar", "Une ao corpo"), ("op_remover", "Remover", "Subtrai do corpo"), ("op_intersecao", "Interseção", "Mantém só a parte comum")];

/// Operação do sólido gerado pela superfície (Engrossar, Fechar, Preencher fronteiras).
fn hyb_op(ui: &mut egui::Ui, op: &mut BoolOp) {
    ui.label(RichText::new(tr("Operação")).weak());
    let todas = [BoolOp::Add, BoolOp::Cut, BoolOp::Intersect];
    let opts: Vec<(&str, &str, &str, bool)> = OPERACOES.iter().zip(todas).map(|((i, n, d), o)| (*i, *n, *d, *op == o)).collect();
    if let Some(i) = icon_choice(ui, &opts) {
        *op = todas[i];
    }
}

/// Operação da Espessura: a camada para fora acrescenta, para dentro remove (o mesmo campo do
/// inverter). Interseção não se aplica a uma camada que fica fora ou dentro da peça.
fn operacao_da_camada(ui: &mut egui::Ui, remove: &mut bool) {
    ui.label(RichText::new(tr("Operação")).weak());
    let opts: Vec<(&str, &str, &str, bool)> = OPERACOES[..2].iter().zip([false, true]).map(|((i, n, d), r)| (*i, *n, *d, *remove == r)).collect();
    if let Some(i) = icon_choice(ui, &opts) {
        *remove = i == 1;
    }
}

/// O "⇄ Inverter direção" padrão do Engrossar: troca as duas espessuras de lado, o mesmo que a seta do
/// 3D faz (`inverter::alternar_feature`).
fn inverter_engrossar(ui: &mut egui::Ui, t: &mut ThickSurface) {
    let mut inv = crate::inverter::engrossar_invertido(t);
    if crate::inverter::botao(ui, &mut inv) {
        crate::inverter::alternar_engrossar(t);
    }
}

fn prim_icon(k: PrimKind) -> &'static str {
    match k {
        PrimKind::Caixa => "prim_caixa",
        PrimKind::Cilindro => "prim_cilindro",
        PrimKind::Esfera => "prim_esfera",
        PrimKind::Cone => "prim_cone",
        PrimKind::Toro => "prim_toro",
        PrimKind::Cunha => "prim_cunha",
        PrimKind::Prisma => "prim_prisma",
    }
}

pub fn default_pattern(i: usize, seed: &Seed) -> PatternKind {
    let axis = seed.curves.first().map(geo_ui::axis_of);
    let s = |x: &str| x.to_string();
    match i {
        0 => PatternKind::Linear { dir: axis.unwrap_or(AxisRef::Origin(OriginAxis::X)), count: s("3"), spacing: s("20"), dir2: None, count2: s("2"), spacing2: s("20"), total: false },
        1 => PatternKind::Circular { axis: axis.unwrap_or(AxisRef::Origin(OriginAxis::Z)), count: s("6"), angle: s("360") },
        3 => PatternKind::Curve { curve: seed.curves.first().cloned().unwrap_or_else(crate::slots::curve), count: s("4"), spacing: s("20"), equal: true, follow: true, reverse: false },
        _ => PatternKind::Points { points: seed.points.clone(), base: PointRef::Origin },
    }
}

/// Opções extras da extrusão: ângulo de saída e parede fina.
pub fn extrude_extras(ui: &mut egui::Ui, e: &mut Extrude, vars: &Vars, doc: &Document, seed: &Seed) {
    // B89: só os campos que valem para o término escolhido
    egui::CollapsingHeader::new(tr("Início e términos por lado")).default_open(false).show(ui, |ui| {
        let campos = fenkra_solidos::termino::campos_do_termino(&e.extent);
        expr(ui, "Início deslocado", &mut e.ends.start, vars, "mm");
        ui.label(RichText::new(tr("Distância do plano do sketch até onde a extrusão começa, na direção dela (vazio = 0).")).weak().small());
        if campos.deslocamento {
            expr(ui, "Deslocamento do término", &mut e.ends.offset, vars, "mm");
            ui.label(RichText::new(tr("Positivo passa do alvo; negativo para antes dele.")).weak().small());
        }
        let um_lado = !matches!(e.extent, Extent::Symmetric(_) | Extent::TwoSides(..));
        if um_lado {
            let mut dois = e.ends.extent2.is_some();
            if crate::editor::check(ui, &mut dois, "término próprio no outro lado").changed() {
                e.ends.extent2 = dois.then(|| Extent::Blind("5".into()));
            }
            if let Some(x2) = &mut e.ends.extent2 {
                crate::editor::extent_ui(ui, "ext_ex2", x2, vars, &["Cego", "Passante", "Até o próximo", "Até o último", "Até plano", "Até a superfície"], doc, seed);
                if fenkra_solidos::termino::campos_do_termino(x2).deslocamento {
                    expr(ui, "Deslocamento do término 2", &mut e.ends.offset2, vars, "mm");
                }
            }
        }
    });
    egui::CollapsingHeader::new(tr("Ângulo de saída e parede fina")).default_open(true).show(ui, |ui| {
        expr(ui, "Ângulo de saída", &mut e.taper, vars, "°");
        if e.taper.trim() != "0" && !matches!(e.extent, Extent::Blind(_)) {
            ui.label(RichText::new(tr("o ângulo vale só com término 'cego'")).color(Color32::from_rgb(255, 170, 60)).small());
        }
        thin_side_ui(ui, &mut e.thin, &mut e.thin_side, vars);
    });
}

pub fn revolve_extras(ui: &mut egui::Ui, r: &mut Revolve, vars: &Vars) {
    let opts = [("revolucao", "Revolução", "acrescenta material", r.op != BoolOp::Cut), ("ranhura", "Ranhura", "remove material", r.op == BoolOp::Cut)];
    if let Some(i) = icon_choice(ui, &opts) {
        r.op = if i == 0 { BoolOp::Add } else { BoolOp::Cut };
    }
    let mut two = r.angle2.is_some();
    // com término até a face, a próxima parede ou o vértice só há um lado
    if r.end.is_none() && crate::editor::check(ui, &mut two, "segundo ângulo (para o outro lado)").changed() {
        r.angle2 = two.then(|| "0".to_string());
    }
    if let Some(a2) = &mut r.angle2 {
        expr(ui, "Ângulo 2", a2, vars, "°");
        ui.label(RichText::new(tr("Primeiro e segundo ângulo somam no máximo 360°.")).weak().small());
    }
    thin_side_ui(ui, &mut r.thin, &mut r.thin_side, vars);
}

/// Pontos de controle do filete variável (B49): cada um tem posição na aresta (% do comprimento) e
/// raio próprio; a seta de cada raio fica no 3D e a transição pode ser suave (spline) ou em retas.
fn controles_ui(ui: &mut egui::Ui, extra: &mut EdgeExtra, vars: &Vars) {
    section(ui, "Pontos de controle");
    let mut tirar = None;
    for (i, c) in extra.controls.iter_mut().enumerate() {
        ui.push_id(("ctrl_filete", i), |ui| {
            ui.label(RichText::new(format!("{} {}", tr("Ponto"), i + 1)).small().strong());
            expr(ui, "Posição do ponto", &mut c.at, vars, "%");
            expr(ui, "Raio do ponto", &mut c.radius, vars, "mm");
            if ui.small_button(tr("✖ Tirar ponto")).clicked() {
                tirar = Some(i);
            }
        });
    }
    if let Some(i) = tirar {
        extra.controls.remove(i);
    }
    if ui.button(tr("+ Ponto de controle")).on_hover_text(tr("Acrescenta um ponto no meio da aresta, com raio próprio; a seta dele no 3D muda o raio.")).clicked() {
        // o novo ponto nasce no meio do maior vão livre
        let mut pos: Vec<f64> = vec![0., 100.];
        pos.extend(extra.controls.iter().filter_map(|c| fenkra_core::expr::eval_str(&c.at, vars).ok()));
        pos.sort_by(f64::total_cmp);
        let (a, b) = pos.windows(2).map(|w| (w[0], w[1])).max_by(|x, y| (x.1 - x.0).total_cmp(&(y.1 - y.0))).unwrap_or((0., 100.));
        extra.controls.push(ControlePonto { at: format!("{}", ((a + b) / 2.).round()), radius: "4".into() });
    }
    if !extra.controls.is_empty() {
        crate::editor::check(ui, &mut extra.smooth, "transição suave (curva passando pelos pontos)");
        ui.label(RichText::new(tr("Sem a transição suave, o raio varia em retas de um ponto ao outro.")).weak().small());
    }
}

/// Variações de filete (constante/variável) e chanfro (distância, duas distâncias, distância+ângulo).
pub fn edge_mode_ui(ui: &mut egui::Ui, o: &mut EdgeOp, vars: &Vars, fillet: bool, picked_faces: &[[f64; 3]]) {
    let cur = match o.mode {
        EdgeMode::Constant => 0,
        EdgeMode::Variable(_) | EdgeMode::TwoDist(_) => 1,
        EdgeMode::DistAngle(_) | EdgeMode::FaceFace(..) => 2,
        EdgeMode::FullRound { .. } => 3,
        EdgeMode::Asym(_) => 4,
    };
    let opts: Vec<(&str, &str, &str, bool)> = if fillet {
        vec![
            ("filete", "Constante", "Mesmo raio ao longo da aresta", cur == 0),
            ("filete_variavel", "Variável", "Raio muda do início ao fim da aresta", cur == 1),
            ("filete_face_face", "Face-face", "Esfera que rola entre duas faces, mesmo sem aresta comum", cur == 2),
            ("filete_completo", "Completo", "Tritangente: consome a face do meio entre duas laterais", cur == 3),
            ("filete_assimetrico", "Assimétrico", "Um raio em cada face da aresta (reta, entre planos); a seta inverte o lado", cur == 4),
        ]
    } else {
        vec![
            ("chanfro_dist", "Distância", "Mesma distância nas duas faces", cur == 0),
            ("chanfro_dist_dist", "2 distâncias", "Uma distância em cada face", cur == 1),
            ("chanfro_dist_angulo", "Dist. + ângulo", "Distância numa face e ângulo", cur == 2),
        ]
    };
    if let Some(i) = icon_choice(ui, &opts) {
        let f = |k: usize| picked_faces.get(k).copied().unwrap_or([0.; 3]);
        o.mode = match (fillet, i) {
            (_, 0) => EdgeMode::Constant,
            (true, 1) => EdgeMode::Variable("3".into()),
            (true, 2) => EdgeMode::FaceFace(f(0), f(1)),
            (true, 4) => EdgeMode::Asym("1".into()),
            (true, _) => EdgeMode::FullRound { mid: f(0), a: f(1), b: f(2) },
            (false, 1) => EdgeMode::TwoDist("2".into()),
            _ => EdgeMode::DistAngle("45".into()),
        };
        if matches!(o.mode, EdgeMode::FaceFace(..) | EdgeMode::FullRound { .. }) {
            o.edges = EdgeSel::AllOfBody;
        }
    }
    match &mut o.mode {
        EdgeMode::Constant => {}
        EdgeMode::Variable(v) => {
            expr(ui, "Raio final", v, vars, "mm");
            controles_ui(ui, &mut o.extra, vars);
        }
        EdgeMode::TwoDist(v) => expr(ui, "Distância 2", v, vars, "mm"),
        EdgeMode::DistAngle(v) => expr(ui, "Ângulo", v, vars, "°"),
        EdgeMode::Asym(v) => expr(ui, "Raio da 2ª face", v, vars, "mm"),
        EdgeMode::FaceFace(..) => {
            ui.label(RichText::new(tr("Clique nas duas faces na viewport (com o comando aberto).")).weak().small());
            ui.label(RichText::new(tr("Lado da esfera")).weak());
            ui.horizontal_wrapped(|ui| {
                for (i, nome, dica) in [
                    (0, "Automático", "Escolhe o lado em que a esfera encosta nas duas faces"),
                    (1, "Preencher canto", "A esfera rola por fora da peça e o filete soma material"),
                    (2, "Arredondar quina", "A esfera rola por dentro da peça e o filete tira material"),
                ] {
                    if ui.selectable_label(o.extra.lado == i, tr(nome)).on_hover_text(tr(dica)).clicked() {
                        o.extra.lado = i;
                    }
                }
            });
            ui.label(RichText::new(tr("Faces sem aresta comum: experimental. O que ficar entre elas é engolido pelo filete.")).weak().small());
        }
        EdgeMode::FullRound { .. } => {
            ui.label(RichText::new(tr("Clique na face do meio e depois nas duas laterais. O raio sai da largura (o valor abaixo é ignorado).")).weak().small());
        }
    }
    if matches!(o.mode, EdgeMode::Variable(_) | EdgeMode::TwoDist(_) | EdgeMode::DistAngle(_) | EdgeMode::Asym(_)) && !matches!(o.edges, EdgeSel::Edges(_)) {
        ui.label(RichText::new(tr("esta variação usa as arestas escolhidas (não 'Todas')")).color(Color32::from_rgb(255, 170, 60)).small());
    }
}

/// Transformação padrão do corpo (0 translação, 1 rotação, 2 simetria, 3 afinidade).
pub fn default_move(i: usize) -> BodyXf {
    let s = |x: &str| x.to_string();
    match i {
        0 => BodyXf::Translate { dir: AxisRef::Origin(OriginAxis::X), dist: s("20") },
        1 => BodyXf::Rotate { axis: AxisRef::Origin(OriginAxis::Z), angle: s("90") },
        2 => BodyXf::Symmetry { plane: PlaneRef::Origin(OriginPlane::YZ) },
        _ => BodyXf::Affinity { plane: PlaneRef::Origin(OriginPlane::XY), fx: s("1"), fy: s("1"), fz: s("2") },
    }
}

/// Linha informativa da aresta escolhida (aba/bainha).
/// Tabela de furos flangeados do usuário: fica nas configurações; o painel lê e acrescenta aqui
/// e o app grava de volta (ver `sync_user_holes`).
static USER_HOLES: std::sync::Mutex<(Vec<(String, f64, f64)>, bool)> = std::sync::Mutex::new((Vec::new(), false));

fn user_holes() -> Vec<(String, f64, f64)> {
    USER_HOLES.lock().map(|g| g.0.clone()).unwrap_or_default()
}

fn add_user_hole(name: &str, d: f64, t: f64) {
    if let Ok(mut g) = USER_HOLES.lock() {
        g.0.retain(|r| r.0 != name);
        g.0.push((name.to_string(), d, t));
        g.1 = true;
    }
}

/// Copia a tabela das configurações para o painel e grava o que o painel cadastrou.
pub fn sync_user_holes(s: &mut crate::settings::Settings) {
    let Ok(mut g) = USER_HOLES.lock() else { return };
    if g.1 {
        s.flanged_holes = g.0.clone();
        g.1 = false;
        s.save();
    } else if g.0 != s.flanged_holes {
        g.0 = s.flanged_holes.clone();
    }
}

/// Planificada: linhas de dobra (centro traço-ponto, limites do arco finos) e o rótulo de cada uma.
pub fn bend_overlay(app: &crate::app::App, ui: &mut egui::Ui, rect: egui::Rect, cam: &crate::render::Camera) {
    if !app.open.doc.sheet.as_ref().is_some_and(|s| s.flat) || app.in_asm() {
        return;
    }
    let Some(r) = app.result.as_ref() else { return };
    if r.bend_lines.is_empty() && r.cut_outlines.is_empty() {
        return;
    }
    let painter = ui.painter_at(rect);
    let v = |p: [f64; 3]| glam::Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32);
    let col = Color32::from_rgb(230, 120, 40);
    // B86: veneziana e estampo não somem da chapa plana: a marca da ferramenta aparece no 3D, a
    // mesma que vai para a camada de ferramenta do DXF
    for o in &r.cut_outlines {
        if !app.open.doc.feature(o.feature).is_some_and(|f| matches!(f.kind, FeatureKind::SmLouver(_) | FeatureKind::SmStamp(_))) {
            continue;
        }
        for l in &o.flat {
            let pts: Vec<egui::Pos2> = l.iter().filter_map(|q| cam.project(rect, v(*q))).collect();
            if pts.len() >= 2 && pts.len() == l.len() {
                painter.add(egui::Shape::line(pts, egui::Stroke::new(1.6, col)));
            }
        }
    }
    for b in &r.bend_lines {
        let seg = |q: [[f64; 3]; 2]| match (cam.project(rect, v(q[0])), cam.project(rect, v(q[1]))) {
            (Some(a), Some(c)) => Some([a, c]),
            _ => None,
        };
        // dobra curva: a linha acompanha a curva; as marcas de começo e fim ficam só nas pontas
        if b.curva.len() > 2 {
            for w in b.curva.windows(2) {
                if let Some([a, c]) = seg([w[0], w[1]]) {
                    painter.line_segment([a, c], egui::Stroke::new(1.6, col));
                }
            }
        }
        // B03: a dobra curva também leva o rótulo, no meio da curva
        let meio_curva = (b.curva.len() > 2).then(|| b.curva[b.curva.len() / 2]).and_then(|q| cam.project(rect, v(q)));
        if let Some(m) = meio_curva.or_else(|| seg(b.center).filter(|_| b.curva.len() <= 2).map(|[a, c]| {
            painter.extend(egui::Shape::dashed_line(&[a, c], egui::Stroke::new(1.6, col), 10., 4.));
            a + (c - a) * 0.5
        })) {
            let g = painter.layout_no_wrap(b.label(), egui::FontId::proportional(crate::acessibilidade::fonte_3d(12.)), col);
            let rr = egui::Rect::from_min_size(m + egui::vec2(6., -g.size().y - 6.), g.size() + egui::vec2(8., 4.));
            painter.rect_filled(rr, 3., Color32::from_rgba_unmultiplied(20, 20, 24, 200));
            painter.galley(rr.min + egui::vec2(4., 2.), g, col);
        }
        // na dobra curva o começo e o fim da zona são cordas, que cruzariam a curva: ficam de fora
        for q in [b.start, b.end].into_iter().filter(|_| b.curva.len() <= 2) {
            if let Some([a, c]) = seg(q) {
                painter.line_segment([a, c], egui::Stroke::new(1., col.gamma_multiply(0.6)));
            }
        }
    }
}

/// Recorte de chapa aberto: o contorno nos dois estados ao mesmo tempo. O do estado que está na
/// tela sai cheio; o do outro (dobrado ou planificado) tracejado, com o nome do estado.
pub fn cut_overlay(app: &crate::app::App, ui: &mut egui::Ui, rect: egui::Rect, cam: &crate::render::Camera) {
    if app.in_asm() {
        return;
    }
    let crate::app::Sel::Feature(id) = app.sel else { return };
    let Some(f) = app.open.doc.feature(id) else { return };
    let FeatureKind::SmCut(_) = &f.kind else { return };
    let Some(r) = app.result.as_ref() else { return };
    let Some(o) = r.cut_outlines.iter().find(|o| o.feature == id) else { return };
    let flat_now = app.open.doc.sheet.as_ref().is_some_and(|s| s.flat);
    let painter = ui.painter_at(rect);
    let v = |p: [f64; 3]| glam::Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32);
    let draw = |loops: &Vec<Vec<[f64; 3]>>, col: Color32, dashed: bool, label: &str| {
        for l in loops {
            let pts: Vec<egui::Pos2> = l.iter().filter_map(|p| cam.project(rect, v(*p))).collect();
            if pts.len() < 2 {
                continue;
            }
            if dashed {
                painter.extend(egui::Shape::dashed_line(&pts, egui::Stroke::new(1.6, col), 8., 4.));
            } else {
                painter.add(egui::Shape::line(pts.clone(), egui::Stroke::new(2., col)));
            }
            if let Some(p) = pts.first() {
                painter.text(*p + egui::vec2(6., -6.), egui::Align2::LEFT_BOTTOM, label, egui::FontId::proportional(crate::acessibilidade::fonte_3d(11.)), col);
            }
        }
    };
    let (cur, other, cur_name, other_name) = if flat_now { (&o.flat, &o.folded, tr("planificada"), tr("dobrada")) } else { (&o.folded, &o.flat, tr("dobrada"), tr("planificada")) };
    let cor = crate::theme::accent(ui.visuals());
    draw(other, cor.gamma_multiply(0.7), true, &other_name);
    draw(cur, cor, false, &cur_name);
}

fn edge_line(ui: &mut egui::Ui, doc: &Document, e: &mut [f64; 3], key: Option<&fenkra_core::EdgeKey>) {
    // B516: a aresta pelo nome (as duas faces vizinhas), não pela coordenada
    let nome = crate::ref_nome::campo_aresta(doc, key, *e);
    cu::do_modelo(ui, "smaba_aresta", "Aresta", Espera::Aresta, e, [0.; 3], &[], nome, crate::ref_nome::dica_aresta_em(*e));
}

/// Linha (dois pontos na face fixa) da dobra, do joggle e da veneziana na caixa universal.
fn campo_linha(ui: &mut egui::Ui, doc: &Document, me: Id, a: &mut [f64; 3], b: &mut [f64; 3]) {
    let vazia = ([0.; 3], [0.; 3]);
    let mut linha = (*a, *b);
    let nome = ancora(doc, me, "linha", meio(*a, *b));
    let dica = tr("Clique na face fixa e desenhe a linha na face, direto no 3D.").to_string();
    cu::do_modelo(ui, "face", "Linha", Espera::Face, &mut linha, vazia, &[], nome, dica);
    (*a, *b) = linha;
}

/// Seções do loft na caixa universal, numeradas e reordenáveis; o clique numa curva de sketch soma.
fn loft_secoes(ui: &mut egui::Ui, doc: &Document, idx: usize, secoes: &mut Vec<Id>) {
    let antes: Vec<Id> = doc.features[..idx].iter().filter(|f| matches!(f.kind, FeatureKind::Sketch(_))).map(|f| f.id).collect();
    let picked: Vec<Id> = cu::cliques(ui.ctx())
        .curvas
        .iter()
        .filter_map(|c| match c {
            CurveRef::SketchCurve { sketch, .. } | CurveRef::SketchLine { sketch, .. } => Some(*sketch),
            _ => None,
        })
        .filter(|id| antes.contains(id))
        .collect();
    let proximo = antes.iter().rev().copied().find(|id| !secoes.contains(id)).unwrap_or(crate::slots::UNSET_SKETCH);
    let novo = move || proximo;
    let nome = |s: &Id| crate::editor::profile_text(doc, *s).text().to_string();
    cu::varios(ui, "secoes", "Perfis em ordem", crate::contrato::TipoEntrada::Sketch, secoes, &picked, &nome, Some(&novo), None, true, &mut |ui, i, s| {
        egui::ComboBox::from_id_salt(("secoes", i)).selected_text(crate::editor::profile_text(doc, *s)).width(crate::ui_ext::largura_lista(ui, 170.)).truncate().show_ui(ui, |ui| crate::editor::profile_options(ui, doc, idx, s));
    });
    // o loft precisa de duas seções: tirar abaixo disso deixa o campo pedindo a escolha
    while secoes.len() < 2 {
        secoes.push(crate::slots::UNSET_SKETCH);
    }
}

/// Nome do que o campo de ponto `campo` do comando `me` guarda (B516), ou o ponto se ainda não tem nome.
fn ancora(doc: &Document, me: Id, campo: &str, p: [f64; 3]) -> String {
    match doc.feature(me) {
        Some(f) => crate::ref_nome::campo_ancora(doc, f, campo, p),
        None => tr("Ponto sem nome (espera o cálculo)").to_string(),
    }
}

/// Meio da linha a–b (a âncora das linhas de dobra, joggle e veneziana é a do meio).
fn meio(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| (a[i] + b[i]) / 2.)
}

#[cfg(test)]
#[path = "espessar_paridade_tests.rs"]
mod espessar_paridade_tests;
