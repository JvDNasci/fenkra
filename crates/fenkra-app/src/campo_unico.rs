// SPDX-License-Identifier: LGPL-2.1-or-later
//! B561: os campos de um elemento só, e os que ainda tinham widget próprio (listas de faces, perfil
//! por sketch, plano, face ou ponto do modelo, recursos e corpos), na mesma caixa de seleção em árvore
//! de `caixa_arvore`: clique no item marca, Del ou X tira, o campo ativo recebe o clique do 3D.
//! Campo novo de seleção entra por aqui (ou por `geo_ui::bag_contrato`): o teste
//! `campos_universais_testes` acusa lista ▾ solta e coordenada no rótulo.

use crate::caixa_arvore::{caixa, Caixa};
use crate::contrato::{Cardinalidade, Entrada, TipoEntrada};
use crate::entradas::Espera;
use crate::geo_ui::Seed;
use crate::i18n::tr;
use eframe::egui::{self, RichText};
use fenkra_core::*;

/// O que a seleção atual do 3D oferece aos campos cujo painel não recebe o `Seed`.
#[derive(Clone, Default)]
pub struct Cliques {
    pub planos: Vec<PlaneRef>,
    pub curvas: Vec<CurveRef>,
}

fn chave_cliques() -> egui::Id {
    egui::Id::new("campo_unico_cliques")
}

/// O editor chama uma vez por quadro, antes de desenhar o painel.
pub fn publicar(ctx: &egui::Context, seed: &Seed) {
    let c = Cliques { planos: seed.planes.clone(), curvas: seed.curves.clone() };
    ctx.data_mut(|d| d.insert_temp(chave_cliques(), c));
}

pub fn cliques(ctx: &egui::Context) -> Cliques {
    ctx.data(|d| d.get_temp(chave_cliques())).unwrap_or_default()
}

fn chave_vistas() -> egui::Id {
    egui::Id::new("caixas_desenhadas")
}

/// A caixa registra que foi desenhada (usado pelos testes para conferir o componente comum).
pub(crate) fn registrar(ctx: &egui::Context, salt: &str) {
    ctx.data_mut(|d| {
        let v = d.get_temp_mut_or_default::<Vec<String>>(chave_vistas());
        if !v.iter().any(|x| x == salt) {
            v.push(salt.to_string());
        }
    });
}

/// Os campos que já passaram pela caixa neste contexto.
#[cfg(test)]
pub fn vistas(ctx: &egui::Context) -> Vec<String> {
    ctx.data(|d| d.get_temp(chave_vistas())).unwrap_or_default()
}

/// A descrição de um campo de um elemento só.
pub struct Unico<'a, T> {
    pub salt: &'a str,
    pub label: &'a str,
    pub espera: Espera,
    /// o valor de "nada escolhido"; `None` = o campo não se esvazia (sempre há um valor)
    pub vazio: Option<T>,
    pub nome: &'a dyn Fn(&T) -> String,
    pub menu: Option<&'a dyn Fn(&mut egui::Ui, &T)>,
    /// sem lista ▾: o valor só vem do 3D
    pub so_3d: bool,
    pub doc: Option<&'a Document>,
}

/// Campo de um elemento só na caixa universal. `editor` é a lista ▾ do botão ✎; `picked` é o que a
/// seleção do 3D oferece (o último troca o escolhido).
pub fn um<T: Clone + PartialEq + Send + Sync + 'static>(ui: &mut egui::Ui, c: Unico<T>, valor: &mut T, picked: &[T], editor: &mut dyn FnMut(&mut egui::Ui, &mut T)) -> egui::Response {
    let mut itens = vec![valor.clone()];
    let atual = valor.clone();
    let branco = move || atual.clone();
    let mesmo = |a: &T, b: &T| a == b;
    let cx = Caixa {
        salt: c.salt,
        label: c.label,
        min: 1,
        entrada: None,
        dono: None,
        dados: None,
        clicados: vec![],
        nome: c.nome,
        origem: None,
        cand: None,
        blank: &branco,
        vazio: c.vazio,
        mesmo: &mesmo,
        navegar: c.doc,
        unico: true,
        sem_lista: c.so_3d,
        so_tirar: false,
        menu: c.menu,
        espera: Some(c.espera),
    };
    let r = caixa(ui, cx, &mut itens, picked, &mut |ui, _, x| editor(ui, x));
    if let Some(x) = itens.into_iter().next() {
        *valor = x;
    }
    r
}

/// Caixa de vários itens sem descritor no comando.
#[allow(clippy::too_many_arguments)]
pub(crate) fn varios<T: Clone + PartialEq + Send + Sync + 'static>(
    ui: &mut egui::Ui,
    salt: &str,
    rotulo: &'static str,
    tipo: TipoEntrada,
    itens: &mut Vec<T>,
    picked: &[T],
    nome: &dyn Fn(&T) -> String,
    branco: Option<&dyn Fn() -> T>,
    doc: Option<&Document>,
    ordenado: bool,
    edit: &mut dyn FnMut(&mut egui::Ui, usize, &mut T),
) {
    let mut e = Entrada::nova("campo", rotulo, tipo, Cardinalidade::Varios { min: 0, max: None }, itens.len());
    e.ordenado = ordenado;
    let primeiro = itens.first().cloned();
    // sem lista ▾, o "branco" nunca é chamado (o botão que o usa não aparece)
    let reserva = move || primeiro.clone().expect("lista sem opção de acrescentar");
    let mesmo = |a: &T, b: &T| a == b;
    let cx = Caixa {
        salt,
        label: rotulo,
        min: 0,
        entrada: Some(&e),
        dono: None,
        dados: None,
        clicados: vec![],
        nome,
        origem: None,
        cand: None,
        blank: branco.unwrap_or(&reserva),
        vazio: None,
        mesmo: &mesmo,
        navegar: doc,
        unico: false,
        sem_lista: branco.is_none(),
        so_tirar: false,
        menu: None,
        espera: None,
    };
    caixa(ui, cx, itens, picked, edit);
}

/// Lista de faces guardadas por ponto (casca, ângulo de saída, espessura, edição direta, faces a
/// abrir). Quem tem chaves as realinha depois com `carry_keys`.
pub fn faces(ui: &mut egui::Ui, salt: &str, rotulo: &'static str, doc: &Document, faces: &mut Vec<[f64; 3]>, keys: &[Option<FaceKey>], picked: &[[f64; 3]]) {
    let antes = faces.clone();
    let nome = move |p: &[f64; 3]| match antes.iter().position(|q| q == p).and_then(|i| keys.get(i)).and_then(|k| k.as_ref()) {
        Some(k) => crate::ref_nome::face(doc, k),
        None => crate::ref_nome::campo_face_no_ponto(doc, *p),
    };
    varios(ui, salt, rotulo, TipoEntrada::Face, faces, picked, &nome, None, Some(doc), false, &mut |_, _, _| {});
}

/// Lista de pontos que só vêm do 3D (centros dos furos flangeados, células excluídas).
pub fn pontos<T: Clone + PartialEq + Send + Sync + 'static>(ui: &mut egui::Ui, salt: &str, rotulo: &'static str, itens: &mut Vec<T>, picked: &[T], nome: &dyn Fn(&T) -> String) {
    varios(ui, salt, rotulo, TipoEntrada::Ponto, itens, picked, nome, None, None, false, &mut |_, _, _| {});
}

/// Lista que nasce fora do painel (peças que o furo cruza, peças do passo): a mesma caixa, com marcação,
/// Del, ✖ e Limpar, sem disputar o clique do 3D com os campos do comando. Devolve o que saiu.
pub fn so_tirar<T: Clone + PartialEq + Send + Sync + 'static>(ui: &mut egui::Ui, salt: &str, rotulo: &'static str, itens: &mut Vec<T>, nome: &dyn Fn(&T) -> String) -> Vec<T> {
    let antes = itens.clone();
    let primeiro = antes.first().cloned();
    // sem botão de acrescentar, o "branco" nunca é chamado
    let reserva = move || primeiro.clone().expect("lista sem opção de acrescentar");
    let mesmo = |a: &T, b: &T| a == b;
    let cx = Caixa {
        salt,
        label: rotulo,
        min: 0,
        entrada: None,
        dono: None,
        dados: None,
        clicados: vec![],
        nome,
        origem: None,
        cand: None,
        blank: &reserva,
        vazio: None,
        mesmo: &mesmo,
        navegar: None,
        unico: false,
        sem_lista: true,
        so_tirar: true,
        menu: None,
        espera: Some(Espera::Corpo),
    };
    let ctx = ui.ctx().clone();
    let ja = crate::campos::suspenso(&ctx);
    crate::campos::suspender(&ctx, true);
    caixa(ui, cx, itens, &[], &mut |_, _, _| {});
    crate::campos::suspender(&ctx, ja);
    antes.into_iter().filter(|x| !itens.contains(x)).collect()
}

/// Face, aresta, ponto ou linha do modelo que o clique no 3D grava direto no comando: a caixa mostra o
/// nome (nunca a coordenada) e o X esvazia para o clique seguinte.
#[allow(clippy::too_many_arguments)]
pub fn do_modelo<T: Clone + PartialEq + Send + Sync + 'static>(ui: &mut egui::Ui, salt: &str, rotulo: &str, espera: Espera, valor: &mut T, vazio: T, picked: &[T], nome: String, dica: String) {
    let atual = valor.clone();
    let texto = move |x: &T| if *x == atual { nome.clone() } else { String::new() };
    let menu = move |ui: &mut egui::Ui, _: &T| {
        ui.label(RichText::new(dica.clone()).weak().small());
    };
    let c = Unico { salt, label: rotulo, espera, vazio: Some(vazio), nome: &texto, menu: Some(&menu), so_3d: true, doc: None };
    um(ui, c, valor, picked, &mut |_, _| {});
}

/// Perfil por sketch (ou curva do wireframe): clique numa curva do sketch troca; ✎ abre a lista.
pub fn sketch(ui: &mut egui::Ui, salt: &str, rotulo: &str, doc: &Document, before: usize, s: &mut Id) {
    let picked: Vec<Id> = cliques(ui.ctx())
        .curvas
        .iter()
        .filter_map(|c| match c {
            CurveRef::SketchCurve { sketch, .. } | CurveRef::SketchLine { sketch, .. } => Some(*sketch),
            _ => None,
        })
        .filter(|id| doc.features.iter().enumerate().any(|(i, f)| f.id == *id && (i < before || doc.is_free(f))))
        .collect();
    let nome = |x: &Id| if crate::slots::is_unset(*x) { String::new() } else { crate::editor::profile_text(doc, *x).text().to_string() };
    let c = Unico { salt, label: rotulo, espera: Espera::Perfil, vazio: Some(crate::slots::UNSET_SKETCH), nome: &nome, menu: None, so_3d: false, doc: None };
    um(ui, c, s, &picked, &mut |ui, v| {
        egui::ComboBox::from_id_salt(salt).selected_text(crate::editor::profile_text(doc, *v)).width(crate::ui_ext::largura_lista(ui, 170.)).truncate().show_ui(ui, |ui| crate::editor::profile_options(ui, doc, before, v));
    });
}

/// Plano (origem ou de referência): clique num plano do 3D ou da árvore troca; ✎ abre a lista.
pub fn plano(ui: &mut egui::Ui, salt: &str, rotulo: &str, doc: &Document, p: &mut PlaneRef, exclude: Option<Id>, vazio: Option<PlaneRef>) {
    let picked = cliques(ui.ctx()).planos;
    let nome = |x: &PlaneRef| crate::scene::plane_ref_name(doc, x);
    let c = Unico { salt, label: rotulo, espera: Espera::Plano, vazio, nome: &nome, menu: None, so_3d: false, doc: None };
    um(ui, c, p, &picked, &mut |ui, v| crate::editor::lista_de_planos(ui, salt, doc, v, exclude));
}

/// Vários recursos do documento (fontes do padrão, abas a desdobrar). `candidatos`: (id, nome).
pub fn recursos(ui: &mut egui::Ui, salt: &str, rotulo: &'static str, itens: &mut Vec<Id>, candidatos: &[(Id, String)]) {
    let nome = |x: &Id| candidatos.iter().find(|c| c.0 == *x).map(|c| c.1.clone()).unwrap_or_else(|| tr("(escolha)").to_string());
    let proximo = candidatos.iter().map(|c| c.0).find(|id| !itens.contains(id));
    let novo = move || proximo.unwrap_or(crate::slots::UNSET_SKETCH);
    let pode: Option<&dyn Fn() -> Id> = if proximo.is_some() { Some(&novo) } else { None };
    varios(ui, salt, rotulo, TipoEntrada::Feature, itens, &[], &nome, pode, None, false, &mut |ui, i, v| escolher_id(ui, (salt, i), v, candidatos));
    // referência perdida continua na lista (e aparece como "(escolha)"): nada some em silêncio
    itens.retain(|x| *x != crate::slots::UNSET_SKETCH);
    let mut vistos = vec![];
    itens.retain(|x| {
        let novo = !vistos.contains(x);
        vistos.push(*x);
        novo
    });
}

fn escolher_id(ui: &mut egui::Ui, salt: impl std::hash::Hash + std::fmt::Debug, v: &mut Id, candidatos: &[(Id, String)]) {
    let atual = candidatos.iter().find(|c| c.0 == *v).map(|c| c.1.clone()).unwrap_or_else(|| tr("(escolha)").to_string());
    egui::ComboBox::from_id_salt(salt).selected_text(atual).width(crate::ui_ext::largura_lista(ui, 170.)).truncate().show_ui(ui, |ui| {
        for (id, n) in candidatos {
            ui.selectable_value(v, *id, n);
        }
    });
}

/// Um recurso ou corpo da lista (corpo ferramenta, punção): caixa de um item com a lista no ✎.
pub fn um_de(ui: &mut egui::Ui, salt: &str, rotulo: &str, v: &mut Id, candidatos: &[(Id, String)]) {
    let nome = |x: &Id| candidatos.iter().find(|c| c.0 == *x).map(|c| c.1.clone()).unwrap_or_else(|| tr("(escolha)").to_string());
    let c = Unico { salt, label: rotulo, espera: Espera::Corpo, vazio: None, nome: &nome, menu: None, so_3d: false, doc: None };
    um(ui, c, v, &[], &mut |ui, x| escolher_id(ui, salt, x, candidatos));
}
