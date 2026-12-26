// SPDX-License-Identifier: LGPL-2.1-or-later
//! ADR 0157: a caixa comum de perfil, linha ou ponto dos comandos. Todo campo `sketch: Id` passa por
//! aqui (`campo_unico::sketch` só repassa), então extrusão, dobra, recorte, aba por perfil e os demais
//! aceitam as mesmas origens. O cálculo de cada origem está em `fenkra_solidos::entrada_perfil`.
//!
//! # Interface para quem mexe no fluxo por cima dela
//!
//! - [`caixa`]`(ui, salt, rotulo, doc, before, &mut id)`: desenha a caixa de um elemento (a mesma de
//!   `campo_unico::um`) e, embaixo dela, "Criar aqui". Grava em `id` um esboço, um domínio ou uma
//!   referência que já existe, ou um **id reservado** ([`e_reservado`]) quando o elemento ainda precisa
//!   ser criado: o painel recebe o documento só para leitura.
//! - [`resolver`]`(ctx, doc, dono, &mut kind)`: o editor chama logo depois do painel, com o documento
//!   para escrita. Troca cada id reservado pelo elemento criado. Nenhum id reservado sai daqui: sem
//!   pedido correspondente, o campo volta a ficar vazio.
//! - Clique no 3D com a caixa ativa: curva de esboço escolhe o esboço; curva ou ponto de referência
//!   entra direto; aresta, eixo ou trecho vira uma curva copiada, associativa. Várias arestas com
//!   Shift viram uma curva só, e trocar de aresta reaproveita a curva em vez de deixar sobras.
//! - "Criar aqui" ([`Modo`]): plano com face, plano com corpo, projetar curva no plano e contorno da
//!   face. Cada operando é outra caixa comum (`<salt>_pl`, `<salt>_fc`, `<salt>_cv`).
//! - Modo novo: acrescente em [`Modo::TODOS`] e em [`receita`]; o resto não muda.

use crate::campo_unico::{cliques, plano, um, Unico};
use crate::entradas::Espera;
use crate::i18n::tr;
use eframe::egui::{self, RichText};
use fenkra_core::*;
use std::collections::{HashMap, HashSet};

/// Curva copiada das arestas clicadas agora.
const DAS_ARESTAS: Id = Id(u64::MAX - 64);
/// Elemento pedido pelo botão "Criar".
const DO_BOTAO: Id = Id(u64::MAX - 63);
/// Dentro de uma receita: o elemento criado pelo passo anterior.
const ANTERIOR: Id = Id(u64::MAX - 62);

/// Marcador de elemento ainda por criar (nunca chega ao documento).
pub fn e_reservado(id: Id) -> bool {
    id == DAS_ARESTAS || id == DO_BOTAO
}

/// Maneiras de criar a entrada sem sair do comando.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Modo {
    #[default]
    PlanoFace,
    PlanoCorpo,
    Projetar,
    Contorno,
}

impl Modo {
    pub const TODOS: [(Modo, &'static str, &'static str); 4] = [
        (Modo::PlanoFace, "Plano com face", "A linha em que o plano corta a face. Serve de linha de dobra, aba e parede fina."),
        (Modo::PlanoCorpo, "Plano com corpo", "O contorno em que o plano corta o corpo inteiro. Clique em qualquer face do corpo."),
        (Modo::Projetar, "Projetar curva no plano", "A curva ou aresta levada ao plano, na direção normal a ele."),
        (Modo::Contorno, "Contorno da face", "A borda de uma face plana, com os furos dela."),
    ];

    fn usa_plano(self) -> bool {
        self != Modo::Contorno
    }

    fn usa_curva(self) -> bool {
        self == Modo::Projetar
    }
}

/// O que a pessoa já escolheu em "Criar aqui".
#[derive(Clone)]
pub struct Rascunho {
    pub aberto: bool,
    pub modo: Modo,
    pub plano: PlaneRef,
    pub face: SurfRef,
    pub curva: CurveRef,
}

impl Default for Rascunho {
    fn default() -> Self {
        Rascunho { aberto: false, modo: Modo::default(), plano: crate::slots::plane(), face: crate::slots::surf(), curva: crate::slots::curve() }
    }
}

/// O resultado de uma receita.
#[derive(Clone, PartialEq, Debug)]
pub enum Pronto {
    /// o elemento já existe no documento
    Existe(Id),
    /// passos a criar, na ordem; o último é a entrada do comando
    Criar(Vec<RefKind>),
}

fn copia_da_face(face: &SurfRef, prop: Propagation) -> Option<Pronto> {
    match face {
        SurfRef::Ref(id) => (!id.a_escolher()).then_some(Pronto::Existe(*id)),
        SurfRef::Face { point, owner, key, .. } => Some(Pronto::Criar(vec![RefKind::SurfExtract { face: *point, owner: *owner, prop, complement: false, expected: None, key: *key }])),
        SurfRef::Plane(_) => None,
    }
}

/// Os elementos que o modo cria com o que já foi escolhido; `None` = ainda falta um operando.
pub fn receita(r: &Rascunho) -> Option<Pronto> {
    let sem_plano = matches!(r.plano, PlaneRef::Datum(id) if id.a_escolher());
    if r.modo.usa_plano() && sem_plano {
        return None;
    }
    // com mais de um trecho, fica o mais perto de onde a face foi clicada
    let near = if let SurfRef::Face { point, .. } = &r.face { Some(*point) } else { None };
    let corta = |a: SurfRef| RefKind::CurveIntersect { a, b: SurfRef::Plane(r.plano), which: 0, near };
    match r.modo {
        Modo::PlanoFace => match &r.face {
            SurfRef::Ref(id) if id.a_escolher() => None,
            SurfRef::Plane(_) => None,
            f => Some(Pronto::Criar(vec![corta(f.clone())])),
        },
        Modo::PlanoCorpo => match copia_da_face(&r.face, Propagation::Completo)? {
            Pronto::Existe(id) => Some(Pronto::Criar(vec![corta(SurfRef::Ref(id))])),
            Pronto::Criar(mut v) => {
                v.push(corta(SurfRef::Ref(ANTERIOR)));
                Some(Pronto::Criar(v))
            }
        },
        Modo::Projetar => match &r.curva {
            CurveRef::Ref(id) if id.a_escolher() => None,
            c => Some(Pronto::Criar(vec![RefKind::CurveProject { curve: c.clone(), plane: r.plano }])),
        },
        Modo::Contorno => copia_da_face(&r.face, Propagation::Nenhuma),
    }
}

type Pedidos = HashMap<Id, Vec<RefKind>>;

fn chave_pedidos() -> egui::Id {
    egui::Id::new("entrada_pedidos")
}

fn chave_criadas() -> egui::Id {
    egui::Id::new("entrada_criadas")
}

fn chave_rascunho(salt: &str) -> egui::Id {
    egui::Id::new(("entrada_rascunho", salt))
}

fn pedir(ctx: &egui::Context, id: Id, passos: Vec<RefKind>) {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Pedidos>(chave_pedidos()).insert(id, passos));
}

/// O que os cliques de agora oferecem ao campo; as arestas viram um pedido de curva copiada.
fn oferta(ctx: &egui::Context, doc: &Document, before: usize) -> Vec<Id> {
    let c = cliques(ctx);
    let mut v: Vec<Id> = vec![];
    let mut arestas: Vec<CurveRef> = vec![];
    for x in &c.curvas {
        match x {
            CurveRef::SketchCurve { sketch, .. } | CurveRef::SketchLine { sketch, .. } => {
                if doc.features.iter().enumerate().any(|(i, f)| f.id == *sketch && (i < before || doc.is_free(f))) {
                    v.push(*sketch);
                }
            }
            CurveRef::Ref(id) => v.push(*id),
            CurveRef::Edge(_) | CurveRef::BodyEdge { .. } | CurveRef::Axis(_) | CurveRef::Segment { .. } => arestas.push(x.clone()),
        }
    }
    v.extend(c.pontos.iter().filter_map(|p| if let PointRef::Ref(id) = p { Some(*id) } else { None }));
    if !arestas.is_empty() {
        let curve = arestas.remove(0);
        pedir(ctx, DAS_ARESTAS, vec![RefKind::CurveCopy { curve, mais: arestas }]);
        v.push(DAS_ARESTAS);
    }
    v
}

/// A caixa comum (ver o topo do arquivo). `before` = posição do comando: esboço posterior não entra.
pub fn caixa(ui: &mut egui::Ui, salt: &str, rotulo: &str, doc: &Document, before: usize, s: &mut Id) {
    let picked = oferta(ui.ctx(), doc, before);
    let nome = |x: &Id| match *x {
        x if e_reservado(x) => tr("Curva").to_string(),
        x if crate::slots::is_unset(x) => String::new(),
        x => crate::editor::profile_text(doc, x).text().to_string(),
    };
    let c = Unico { salt, label: rotulo, espera: Espera::Perfil, vazio: Some(crate::slots::UNSET_SKETCH), nome: &nome, menu: None, so_3d: false, doc: None };
    um(ui, c, s, &picked, &mut |ui, v| {
        egui::ComboBox::from_id_salt(salt).selected_text(crate::editor::profile_text(doc, *v)).width(crate::ui_ext::largura_lista(ui, 170.)).truncate().show_ui(ui, |ui| crate::editor::profile_options(ui, doc, before, v));
    });
    criar_aqui(ui, salt, doc, s);
}

fn criar_aqui(ui: &mut egui::Ui, salt: &str, doc: &Document, s: &mut Id) {
    let k = chave_rascunho(salt);
    let mut r: Rascunho = ui.ctx().data(|d| d.get_temp(k)).unwrap_or_default();
    let botao = ui.selectable_label(r.aberto, RichText::new(format!("＋ {}", tr("Criar aqui"))).small());
    if botao.on_hover_text(tr("Cria a linha ou o contorno a partir da peça, sem sair do comando: interseção, projeção ou borda de face. O elemento segue o modelo.")).clicked() {
        r.aberto = !r.aberto;
    }
    if r.aberto {
        ui.indent((salt, "criar"), |ui| {
            ui.horizontal_wrapped(|ui| {
                for (m, t, dica) in Modo::TODOS {
                    ui.selectable_value(&mut r.modo, m, tr(t)).on_hover_text(tr(dica));
                }
            });
            if r.modo.usa_plano() {
                plano(ui, &format!("{salt}_pl"), "Plano", doc, &mut r.plano, None, Some(crate::slots::plane()));
            }
            if r.modo.usa_curva() {
                let nome = |x: &CurveRef| if *x == crate::slots::curve() { String::new() } else { crate::geo_ui::curve_name(doc, x) };
                let sc = format!("{salt}_cv");
                let c = Unico { salt: &sc, label: "Curva", espera: Espera::Curva, vazio: Some(crate::slots::curve()), nome: &nome, menu: None, so_3d: true, doc: None };
                let picked = cliques(ui.ctx()).curvas;
                um(ui, c, &mut r.curva, &picked, &mut |_, _| {});
            } else {
                let nome = |x: &SurfRef| if *x == crate::slots::surf() { String::new() } else { crate::geo_ui::surf_name(doc, x) };
                let sf = format!("{salt}_fc");
                let c = Unico { salt: &sf, label: "Face", espera: Espera::Superficie, vazio: Some(crate::slots::surf()), nome: &nome, menu: None, so_3d: true, doc: None };
                let picked = cliques(ui.ctx()).faces;
                um(ui, c, &mut r.face, &picked, &mut |_, _| {});
            }
            let pronto = receita(&r);
            let b = ui.add_enabled(pronto.is_some(), egui::Button::new(tr("Criar")).small()).on_disabled_hover_text(tr("Escolha no 3D o que falta nos campos acima."));
            if let (true, Some(p)) = (b.clicked(), pronto) {
                match p {
                    Pronto::Existe(id) => *s = id,
                    Pronto::Criar(passos) => {
                        pedir(ui.ctx(), DO_BOTAO, passos);
                        *s = DO_BOTAO;
                    }
                }
                r = Rascunho::default();
            }
        });
    }
    ui.ctx().data_mut(|d| d.insert_temp(k, r));
}

/// A curva que esta caixa criou e só o comando `dono` usa pode mudar no lugar, sem deixar sobra.
fn pode_reaproveitar(doc: &Document, criadas: &HashSet<Id>, antiga: Id, dono: Id) -> bool {
    criadas.contains(&antiga)
        && matches!(doc.reference(antiga).map(|r| &r.kind), Some(RefKind::CurveCopy { .. }))
        && !doc.references.iter().any(|r| r.kind.deps().contains(&antiga))
        && !doc.features.iter().any(|f| f.id != dono && Document::refs_of(&f.kind).contains(&antiga))
}

/// Troca os ids reservados de `kind` por elementos criados no documento. Devolve se criou ou mudou algum.
pub fn resolver(ctx: &egui::Context, doc: &mut Document, dono: Id, kind: &mut FeatureKind) -> bool {
    let pedidos: Pedidos = ctx.data_mut(|d| {
        let p = d.get_temp(chave_pedidos()).unwrap_or_default();
        d.remove::<Pedidos>(chave_pedidos());
        p
    });
    let ids = |k: &FeatureKind| {
        let mut v: Vec<Id> = vec![];
        k.clone().walk(&mut |x| v.push(*x), &mut |_| {});
        v
    };
    let agora = ids(kind);
    if !agora.iter().any(|x| e_reservado(*x)) {
        return false;
    }
    let antes = doc.feature(dono).map(|f| ids(&f.kind)).filter(|v| v.len() == agora.len()).unwrap_or_default();
    let mut criadas: HashSet<Id> = ctx.data(|d| d.get_temp(chave_criadas())).unwrap_or_default();
    let mut trocas: HashMap<usize, Id> = HashMap::new();
    for (i, x) in agora.iter().enumerate().filter(|(_, x)| e_reservado(**x)) {
        let Some(passos) = pedidos.get(x).filter(|p| !p.is_empty()) else {
            trocas.insert(i, crate::slots::UNSET_SKETCH);
            continue;
        };
        let antiga = antes.get(i).copied().filter(|a| *x == DAS_ARESTAS && pode_reaproveitar(doc, &criadas, *a, dono));
        if let Some(r) = antiga.and_then(|a| doc.references.iter_mut().find(|r| r.id == a)) {
            r.kind = passos[0].clone();
            trocas.insert(i, r.id);
            continue;
        }
        let mut ultimo = ANTERIOR;
        let mut feitos: Vec<Id> = vec![];
        for p in passos {
            let mut p = p.clone();
            p.walk(
                &mut |y| {
                    if *y == ANTERIOR {
                        *y = ultimo;
                    }
                },
                &mut |_| {},
            );
            ultimo = doc.add_geometry(p);
            criadas.insert(ultimo);
            feitos.push(ultimo);
        }
        // o passo do meio (a pele do corpo) só serve ao último: não polui o 3D
        feitos.pop();
        for r in doc.references.iter_mut().filter(|r| feitos.contains(&r.id)) {
            r.visible = false;
        }
        trocas.insert(i, ultimo);
    }
    ctx.data_mut(|d| d.insert_temp(chave_criadas(), criadas));
    let mut i = 0;
    kind.walk(
        &mut |x| {
            if let Some(n) = trocas.get(&i) {
                *x = *n;
            }
            i += 1;
        },
        &mut |_| {},
    );
    true
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::geo_ui::Seed;

    fn quadro(ctx: &egui::Context, sel: u64, f: impl FnOnce(&mut egui::Ui)) {
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600., 900.))), ..Default::default() };
        let mut f = Some(f);
        let mut saida = ctx.run_ui(raw, |root| {
            let mut ui = root.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(egui::pos2(8., 8.), egui::vec2(380., 880.))));
            crate::campos::inicio(ui.ctx(), 1, sel);
            if let Some(f) = f.take() {
                f(&mut ui);
            }
            crate::campos::fim(ui.ctx());
        });
        saida.textures_delta.clear();
    }

    fn dobra(sketch: Id) -> FeatureKind {
        FeatureKind::SmBend(SmBend { a: [0.; 3], b: [0.; 3], angle: "90".into(), radius: None, flip: false, down: false, sketch: Some(sketch), position: 0, cega: None })
    }

    fn linha_de(k: &FeatureKind) -> Id {
        let FeatureKind::SmBend(b) = k else { panic!("dobra") };
        b.sketch.expect("linha")
    }

    fn aresta(x: f64) -> CurveRef {
        CurveRef::Edge(vec![[x, 0., 2.], [x, 50., 2.]])
    }

    /// Um quadro do painel como o editor faz: publica os cliques, desenha e resolve.
    fn passo(ctx: &egui::Context, doc: &mut Document, dono: Id, sel: u64, seed: Seed) {
        let mut k = doc.feature(dono).unwrap().kind.clone();
        let leitura = doc.clone();
        quadro(ctx, sel, |ui| {
            crate::campo_unico::publicar(ui.ctx(), &seed);
            let FeatureKind::SmBend(b) = &mut k else { unreachable!() };
            caixa(ui, "ent", "Linha", &leitura, 1, b.sketch.as_mut().unwrap());
        });
        resolver(ctx, doc, dono, &mut k);
        doc.feature_mut(dono).unwrap().kind = k;
    }

    #[test]
    fn aresta_clicada_vira_curva_e_trocar_nao_deixa_sobra() {
        let ctx = egui::Context::default();
        let mut d = Document::new("entrada");
        let f = d.add_feature(dobra(crate::slots::UNSET_SKETCH));
        passo(&ctx, &mut d, f, 0, Seed::default());
        assert!(d.references.is_empty() && linha_de(&d.feature(f).unwrap().kind).a_escolher(), "sem clique nada é criado");
        passo(&ctx, &mut d, f, 1, Seed { curves: vec![aresta(50.)], ..Default::default() });
        let id = linha_de(&d.feature(f).unwrap().kind);
        assert_eq!(d.references.len(), 1);
        assert_eq!(d.reference(id).unwrap().kind, RefKind::CurveCopy { curve: aresta(50.), mais: vec![] });
        // o campo volta a ser o ativo e recebe outra aresta: a mesma curva muda
        crate::campos::focar(&ctx, crate::geo_ui::id_do_campo("ent"));
        passo(&ctx, &mut d, f, 2, Seed { curves: vec![aresta(30.)], ..Default::default() });
        assert_eq!(linha_de(&d.feature(f).unwrap().kind), id);
        assert_eq!(d.references.len(), 1);
        assert_eq!(d.reference(id).unwrap().kind, RefKind::CurveCopy { curve: aresta(30.), mais: vec![] });
    }

    #[test]
    fn curva_de_referencia_entra_direto() {
        let ctx = egui::Context::default();
        let mut d = Document::new("entrada");
        let c = d.add_geometry(RefKind::CurveCopy { curve: aresta(10.), mais: vec![] });
        let f = d.add_feature(dobra(crate::slots::UNSET_SKETCH));
        passo(&ctx, &mut d, f, 0, Seed::default());
        passo(&ctx, &mut d, f, 1, Seed { curves: vec![CurveRef::Ref(c)], ..Default::default() });
        assert_eq!(linha_de(&d.feature(f).unwrap().kind), c);
        assert_eq!(d.references.len(), 1);
    }

    #[test]
    fn receita_pede_o_que_falta_e_encadeia_os_passos() {
        let face = SurfRef::Face { point: [20., 25., 2.], normal: [0., 0., 1.], owner: None, key: None };
        let yz = PlaneRef::Origin(OriginPlane::YZ);
        let mut r = Rascunho::default();
        for (m, ..) in Modo::TODOS {
            r.modo = m;
            assert_eq!(receita(&r), None, "{m:?} vazio");
        }
        r = Rascunho { modo: Modo::PlanoCorpo, plano: yz, face: face.clone(), ..Default::default() };
        let Some(Pronto::Criar(passos)) = receita(&r) else { panic!("receita") };
        assert_eq!(passos.len(), 2);
        // aplicada no documento: a interseção aponta para a pele criada no passo anterior
        let ctx = egui::Context::default();
        let mut d = Document::new("entrada");
        let f = d.add_feature(dobra(crate::slots::UNSET_SKETCH));
        pedir(&ctx, DO_BOTAO, passos);
        let mut k = dobra(DO_BOTAO);
        assert!(resolver(&ctx, &mut d, f, &mut k));
        assert_eq!(d.references.len(), 2);
        let RefKind::CurveIntersect { a: SurfRef::Ref(pele), .. } = d.reference(linha_de(&k)).unwrap().kind.clone() else { panic!("interseção") };
        assert!(matches!(d.reference(pele).unwrap().kind, RefKind::SurfExtract { prop: Propagation::Completo, .. }));
        assert!(!d.reference(pele).unwrap().visible, "a pele auxiliar fica oculta");
    }

    #[test]
    fn id_reservado_nunca_chega_ao_documento() {
        let ctx = egui::Context::default();
        let mut d = Document::new("entrada");
        let f = d.add_feature(dobra(crate::slots::UNSET_SKETCH));
        let mut k = dobra(DO_BOTAO);
        assert!(resolver(&ctx, &mut d, f, &mut k));
        assert!(linha_de(&k).a_escolher(), "sem pedido o campo fica vazio");
        assert!(d.references.is_empty());
    }
}
