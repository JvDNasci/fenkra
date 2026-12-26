// SPDX-License-Identifier: LGPL-2.1-or-later
//! Parâmetro medido: o valor de uma medida mantida vira parâmetro e acompanha a peça (ADR 0155).
//!
//! Depois de cada cálculo a medida é lida de novo e, se o número mudou, o parâmetro recebe o valor e a
//! peça é calculada outra vez. Duas proteções contra círculo: a análise do documento
//! ([`Document::circulo_da_medida`]) recusa quando o elemento medido depende do parâmetro; e um limite
//! de rodadas pega o que ela não vê, como um corte posterior que muda a área medida. Nos dois casos o
//! parâmetro para no último valor e avisa.
//!
//! Só leitura exata pode ser seguida. As que saem da malha de tela (comprimento de curva, perímetro,
//! distância mínima entre faces) mudam com a qualidade de exibição e fariam a peça mudar junto.

use crate::i18n::tr;
use crate::medir::{self, Geo, Linha, Unidade, Valor};
use eframe::egui;
use fenkra_core::param_medido::ProblemaMedida;
use fenkra_core::{Document, ElemMedida, Id, Medida, RefMedida, Unit};
use fenkra_solidos::RecomputeResult;

/// Quantas vezes seguidas o próprio programa mexeu no documento, sem a pessoa editar.
#[derive(Default)]
pub struct Controle {
    /// documento como ficou na última atualização; calculado igual, a rodada é a seguinte
    ultimo: Option<Document>,
    rodada: usize,
}

/// O que uma atualização fez.
#[derive(Default, Debug)]
pub struct Mudanca {
    /// algum valor mudou: a peça precisa de outro cálculo
    pub valor: bool,
    /// algum aviso apareceu ou sumiu
    pub aviso: bool,
    /// parâmetros que acabaram de parar
    pub pararam: Vec<Id>,
}

/// Número como fica na expressão: 0,001 mm (e mm²) e 0,00001°. As posições da malha têm precisão
/// simples, então mais casas trariam ruído para a peça.
pub fn numero(v: f64, u: Unidade) -> String {
    let t = if u == Unidade::Grau { format!("{v:.5}") } else { format!("{v:.3}") };
    let t = t.trim_end_matches('0').trim_end_matches('.');
    if t == "-0" { "0".into() } else { t.into() }
}

/// Nome-base do parâmetro para uma leitura, no idioma da interface. Nome de parâmetro só aceita letra sem
/// acento: "Área" vira "Area".
pub fn nome_de(rotulo: &str) -> String {
    let base: String = tr(rotulo)
        .chars()
        .filter_map(|c| match c {
            'Á' | 'À' | 'Â' | 'Ã' => Some('A'),
            'á' | 'à' | 'â' | 'ã' => Some('a'),
            'É' | 'Ê' => Some('E'),
            'é' | 'ê' => Some('e'),
            'Í' => Some('I'),
            'í' => Some('i'),
            'Ó' | 'Ô' | 'Õ' => Some('O'),
            'ó' | 'ô' | 'õ' => Some('o'),
            'ú' => Some('u'),
            'ç' => Some('c'),
            'Δ' => Some('D'),
            c => c.is_ascii_alphabetic().then_some(c),
        })
        .collect();
    if base.is_empty() { "Medida".into() } else { base }
}

pub fn unidade(u: Unidade) -> Unit {
    match u {
        Unidade::Mm => Unit::Comprimento,
        Unidade::Grau => Unit::Angulo,
        Unidade::Mm2 => Unit::Numero,
    }
}

/// A referência segue o modelo? Sem chave só há o ponto clicado, que fica parado quando a peça muda.
fn ligada(r: &RefMedida) -> bool {
    match r.elem {
        ElemMedida::Face => r.face.is_some(),
        ElemMedida::Aresta | ElemMedida::Vertice => r.aresta.is_some(),
    }
}

/// A leitura vem da geometria exata (e não da malha de tela)?
fn exata(rotulo: &str, geos: &[Geo]) -> bool {
    let reto = geos.iter().all(|g| matches!(g, Geo::Ponto(_) | Geo::Reta { .. }));
    match rotulo {
        "Raio" | "Diâmetro" | "Área" | "Ângulo" | "Plano a plano" | "Eixo a eixo" | "Centro a centro" | "ΔX" | "ΔY" | "ΔZ" => true,
        "Comprimento" | "Distância mínima" => reto,
        _ => false,
    }
}

/// Leituras numéricas da medida e, em cada uma, se um parâmetro pode segui-la.
fn leituras(r: &RecomputeResult, m: &Medida) -> Result<Vec<(Linha, bool)>, ProblemaMedida> {
    if !m.a.iter().chain(&m.b).all(ligada) {
        return Err(ProblemaMedida::Perdida);
    }
    let mut todas = m.clone();
    todas.campos.clear();
    let l = medir::avaliar(r, &todas);
    if l.orfa() || l.falta.is_some() {
        return Err(ProblemaMedida::Perdida);
    }
    let geos: Vec<Geo> = m.a.iter().chain(&m.b).filter_map(|x| medir::resolver(r, x)).collect();
    Ok(l.linhas
        .into_iter()
        .filter(|x| matches!(x.valor, Valor::Num(..)))
        .map(|x| {
            let e = exata(x.rotulo, &geos);
            (x, e)
        })
        .collect())
}

/// Leituras que um parâmetro pode seguir (vazio: nenhuma exata, ou elemento sem ligação com o modelo).
pub fn seguiveis(r: &RecomputeResult, m: &Medida) -> Vec<Linha> {
    leituras(r, m).unwrap_or_default().into_iter().filter(|(_, e)| *e).map(|(l, _)| l).collect()
}

fn valor_de(r: &RecomputeResult, m: &Medida, leitura: &str) -> Result<String, ProblemaMedida> {
    match leituras(r, m)?.into_iter().find(|(l, _)| l.rotulo == leitura) {
        Some((Linha { valor: Valor::Num(v, u), .. }, true)) if v.is_finite() => Ok(numero(v, u)),
        Some((_, false)) => Err(ProblemaMedida::DaMalha),
        _ => Err(ProblemaMedida::Perdida),
    }
}

/// Lê as medidas no resultado e atualiza os parâmetros que as seguem. `rodada` conta as atualizações
/// seguidas sem edição da pessoa: com N parâmetros medidos em fila, a última acerta na rodada N; se
/// ainda há valor mudando depois disso, ele está perseguindo a si mesmo.
pub fn atualizar(doc: &mut Document, r: &RecomputeResult, rodada: usize) -> Mudanca {
    let total = doc.params.iter().filter(|p| p.medido.is_some()).count();
    let lidos: Vec<(Id, Result<String, ProblemaMedida>)> = doc
        .params
        .iter()
        .filter_map(|p| {
            let l = p.medido.as_ref()?;
            // medida apagada: o aviso sai do próprio documento
            let m = doc.medida(l.medida)?;
            let v = match doc.circulo_da_medida(&p.name, m) {
                Some(c) => Err(c),
                None => valor_de(r, m, &l.leitura),
            };
            Some((p.id, v))
        })
        .collect();
    let mut out = Mudanca::default();
    for (id, lido) in lidos {
        let Some(p) = doc.params.iter_mut().find(|p| p.id == id) else { continue };
        let Some(l) = p.medido.as_mut() else { continue };
        let problema = match lido {
            Ok(t) if t == p.expr => None,
            Ok(_) if rodada >= total => Some(ProblemaMedida::NaoEstabiliza),
            Ok(t) => {
                p.expr = t;
                out.valor = true;
                None
            }
            Err(e) => Some(e),
        };
        if l.problema != problema {
            if l.problema.is_none() {
                out.pararam.push(id);
            }
            l.problema = problema;
            out.aviso = true;
        }
    }
    out
}

/// Chegou o resultado de um cálculo do documento aberto. Não conta como edição da pessoa: não cria passo
/// no desfazer (desfazer volta o retrato inteiro, com o valor que a medida tinha).
pub fn resultado_chegou(app: &mut crate::app::App, r: &RecomputeResult, calculado: Option<&Document>) {
    let d = &app.open.doc;
    if app.open.frozen.is_some() || !d.params.iter().any(|p| p.medido.is_some()) {
        return;
    }
    // peça incompleta ou em outro estado (interrompida, marcador no meio, planificada) não é a peça medida
    let parcial = r.cancelado || !r.desatualizados.is_empty() || r.param_error.is_some() || d.rollback < d.features.len();
    if parcial || d.sheet.as_ref().is_some_and(|s| s.flat) {
        return;
    }
    let c = &mut app.param_medido;
    c.rodada = if c.ultimo.is_some() && c.ultimo.as_ref() == calculado { c.rodada + 1 } else { 0 };
    let m = atualizar(&mut app.open.doc, r, c.rodada);
    if m.valor || m.aviso {
        app.open.modified = true;
    }
    app.param_medido.ultimo = Some(app.open.doc.clone());
    if !m.pararam.is_empty() {
        let avisos = app.open.doc.avisos_param();
        for id in m.pararam {
            if let Some(t) = crate::param_ui::avisos_do_param_texto(&avisos, id) {
                app.toast(t, true);
            }
        }
    }
}

/// Itens do menu da medida: uma linha por leitura que um parâmetro pode seguir. Devolve a escolhida.
pub fn menu(ui: &mut egui::Ui, r: Option<&RecomputeResult>, m: &Medida) -> Option<&'static str> {
    let linhas = r.map(|r| seguiveis(r, m)).unwrap_or_default();
    let mut out = None;
    if linhas.is_empty() {
        ui.add_enabled(false, egui::Button::new(tr("Criar parâmetro que segue a medida")))
            .on_disabled_hover_text(tr("Esta medida não tem leitura exata para seguir. Meça raio, área, ângulo, aresta reta ou a distância entre planos ou eixos."));
        return None;
    }
    ui.menu_button(tr("Criar parâmetro que segue a medida"), |ui| {
        for l in linhas {
            let Valor::Num(v, u) = l.valor else { continue };
            if ui.button(format!("{} = {} {}", tr(l.rotulo), numero(v, u), u.texto())).clicked() {
                out = Some(l.rotulo);
                ui.close();
            }
        }
    })
    .response
    .on_hover_text(tr("O parâmetro acompanha a medida: quando a peça muda, ele muda junto. Use em comandos que vêm depois do elemento medido."));
    out
}

/// Cria o parâmetro que segue a leitura escolhida no menu.
pub fn criar(app: &mut crate::app::App, medida: Id, leitura: &str) {
    let Some(m) = app.open.doc.medida(medida).cloned() else { return };
    let achado = app.result.as_ref().and_then(|r| seguiveis(r, &m).into_iter().find(|l| l.rotulo == leitura));
    let Some(Linha { valor: Valor::Num(v, u), .. }) = achado else { return };
    let d = &mut app.open.doc;
    let n = d.unique_name(&nome_de(leitura));
    match d.add_param_medido(&n, medida, leitura, &numero(v, u), unidade(u)) {
        Ok(_) => app.toast(format!("{} {n} = {}", tr("Parâmetro criado:"), numero(v, u)), false),
        Err(e) => app.toast(e.to_string(), true),
    }
}

#[cfg(test)]
#[path = "param_medido_testes.rs"]
mod testes;
