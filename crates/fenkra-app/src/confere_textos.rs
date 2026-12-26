// SPDX-License-Identifier: LGPL-2.1-or-later
//! Confere a tela já montada: texto em cima de texto e texto cortado pela borda. Vale para qualquer
//! painel, porque olha o que o egui vai pintar e não o código de cada um. Liga nas capturas
//! (`FENKRA_DEMO_FOTO` e `FENKRA_DEMO_CATALOGO`), que gravam o resultado em `<foto>.textos.json`.

use eframe::egui::{self, Rect, Shape};
use std::sync::Mutex;

/// Parte do texto menor que pode estar coberta: folga da letra, não sobreposição.
const COBERTO: f32 = 0.15;
/// Parte da largura que precisa aparecer.
const VISIVEL: f32 = 0.9;

#[derive(Clone, Debug, PartialEq)]
pub enum Defeito {
    Sobre(String, String, Rect),
    Cortado(String, Rect),
    /// palavra quebrada no meio: o campo ficou estreito demais para o texto
    Espremido(String, Rect),
}

struct Texto {
    texto: String,
    /// caixa de cada linha: a de um parágrafo inteiro acusaria o que só está ao lado da linha curta
    linhas: Vec<Rect>,
    caixa: Rect,
    clip: Rect,
    quebrado: bool,
}

/// Alguma linha termina no meio de uma palavra?
fn quebra_palavra(g: &egui::Galley) -> bool {
    let linhas: Vec<(String, bool)> = g.rows.iter().map(|r| (r.row.text(), r.ends_with_newline)).collect();
    linhas.windows(2).any(|w| {
        !w[0].1 && w[0].0.chars().last().is_some_and(char::is_alphabetic) && w[1].0.chars().next().is_some_and(char::is_alphabetic)
    })
}

static ULTIMO: Mutex<Vec<Defeito>> = Mutex::new(Vec::new());

/// Textos visíveis de cada camada.
fn textos(ctx: &egui::Context) -> Vec<Vec<Texto>> {
    let camadas: Vec<egui::LayerId> = ctx.memory(|m| m.layer_ids().collect());
    ctx.graphics(|g| {
        camadas
            .iter()
            .filter_map(|c| g.get(*c))
            .map(|lista| {
                lista
                    .all_entries()
                    .filter_map(|s| match &s.shape {
                        Shape::Text(t) if !t.galley.text().trim().is_empty() && t.opacity_factor > 0.05 => {
                            let d = t.pos.to_vec2();
                            Some(Texto {
                                texto: t.galley.text().to_string(),
                                linhas: t.galley.rows.iter().map(|r| r.row.visuals.mesh_bounds.translate(d + r.pos.to_vec2())).filter(|r| r.is_positive()).collect(),
                                caixa: t.galley.mesh_bounds.translate(d),
                                clip: s.clip_rect,
                                quebrado: quebra_palavra(&t.galley),
                            })
                        }
                        _ => None,
                    })
                    .filter(|t| t.caixa.is_positive() && t.clip.intersect(t.caixa).is_positive())
                    .collect()
            })
            .collect()
    })
}

pub fn medir(ctx: &egui::Context) -> Vec<Defeito> {
    let mut achados = vec![];
    for camada in textos(ctx) {
        for (i, a) in camada.iter().enumerate() {
            let (ra, va) = (a.caixa, a.caixa.intersect(a.clip));
            if a.quebrado {
                achados.push(Defeito::Espremido(a.texto.clone(), ra));
            }
            // cortado de lado, e não só rolado para fora em cima ou embaixo
            if va.width() < VISIVEL * ra.width() && va.height() > 0.6 * ra.height() {
                achados.push(Defeito::Cortado(a.texto.clone(), ra));
            }
            for b in &camada[i + 1..] {
                // o mesmo texto no mesmo lugar é reforço (contorno, negrito), não defeito
                if !va.intersects(b.caixa) || (a.texto == b.texto && ra.min.distance(b.caixa.min) < 2.) {
                    continue;
                }
                let par = a.linhas.iter().flat_map(|x| b.linhas.iter().map(move |y| (x, y))).find_map(|(x, y)| {
                    let comum = x.intersect(a.clip).intersect(y.intersect(b.clip));
                    (comum.is_positive() && comum.area() > COBERTO * x.area().min(y.area())).then_some(comum)
                });
                if let Some(comum) = par {
                    achados.push(Defeito::Sobre(a.texto.clone(), b.texto.clone(), comum));
                }
            }
        }
    }
    achados
}

fn pedido() -> bool {
    ["FENKRA_DEMO_FOTO", "FENKRA_DEMO_CATALOGO", "FENKRA_DEMO_CATALOGO_PASSO"].iter().any(|v| std::env::var_os(v).is_some())
}

/// Liga a conferência no fim de cada quadro, só nas capturas.
pub fn ligar(ctx: &egui::Context) {
    if pedido() {
        ctx.on_end_pass("confere_textos", std::sync::Arc::new(|ui| {
            let m = medir(ui.ctx());
            if let Ok(mut g) = ULTIMO.lock() {
                *g = m;
            }
        }));
    }
}

/// Grava o que o último quadro tinha, ao lado da foto. Sem defeito, a lista sai vazia.
pub fn gravar(foto: &str) {
    let lista = ULTIMO.lock().map(|g| g.clone()).unwrap_or_default();
    let caixa = |r: &Rect| [r.left(), r.top(), r.right(), r.bottom()].map(|v| v.round() as i32);
    let v: Vec<_> = lista
        .iter()
        .map(|d| match d {
            Defeito::Sobre(a, b, r) => serde_json::json!({ "tipo": "sobre", "a": a, "b": b, "caixa": caixa(r) }),
            Defeito::Espremido(a, r) => serde_json::json!({ "tipo": "espremido", "a": a, "caixa": caixa(r) }),
            Defeito::Cortado(a, r) => serde_json::json!({ "tipo": "cortado", "a": a, "caixa": caixa(r) }),
        })
        .collect();
    let _ = std::fs::write(format!("{foto}.textos.json"), serde_json::Value::from(v).to_string());
}

#[cfg(test)]
mod testes {
    use super::*;
    use egui::{pos2, vec2, Align2, FontId};
    use std::sync::Arc;

    fn rodar(f: impl Fn(&egui::Painter) + 'static) -> Vec<Defeito> {
        let ctx = egui::Context::default();
        let saida = Arc::new(Mutex::new(vec![]));
        let s = saida.clone();
        ctx.on_end_pass("teste", Arc::new(move |ui| *s.lock().unwrap() = medir(ui.ctx())));
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(400., 300.))), ..Default::default() };
        let mut out = ctx.run_ui(raw, |ui| f(ui.painter()));
        out.textures_delta.clear();
        let v = saida.lock().unwrap().clone();
        v
    }

    #[test]
    fn acha_texto_sobre_texto_e_texto_cortado() {
        let t = |p: &egui::Painter, x: f32, y: f32, s: &str| {
            p.text(pos2(x, y), Align2::LEFT_TOP, s, FontId::proportional(14.), crate::theme::cor_de([0, 0, 0]));
        };
        assert!(matches!(rodar(move |p| { t(p, 20., 20., "-3000 N"); t(p, 24., 22., "193 %"); }).as_slice(), [Defeito::Sobre(..)]));
        assert_eq!(rodar(move |p| { t(p, 20., 20., "-3000 N"); t(p, 20., 60., "193 %"); }), vec![], "linhas separadas");
        assert!(matches!(rodar(move |p| t(&p.with_clip_rect(Rect::from_min_size(pos2(0., 0.), vec2(50., 300.))), 20., 20., "texto comprido")).as_slice(), [Defeito::Cortado(..)]));
        // parágrafo que quebra entre palavras é normal; letra por letra não
        let em = |largura: f32| rodar(move |p| {
            let g = p.layout("G2 curvatura".into(), FontId::proportional(14.), crate::theme::cor_de([0, 0, 0]), largura);
            p.galley(pos2(20., 20.), g, crate::theme::cor_de([0, 0, 0]));
        });
        assert_eq!(em(70.), vec![]);
        assert!(matches!(em(12.).as_slice(), [Defeito::Espremido(..)]));
    }

    /// Rótulos do 3D que caem no mesmo ponto descem até caber, em vez de se cobrirem.
    #[test]
    fn etiquetas_no_mesmo_ponto_nao_se_cobrem() {
        let v = rodar(|p| {
            for s in ["-3000 N", "193 %", "49 %"] {
                crate::corte3d_ui::etiqueta_livre(p, pos2(50., 50.), s, None);
            }
        });
        assert_eq!(v, vec![]);
    }
}
