// SPDX-License-Identifier: LGPL-2.1-or-later
//! Medida rápida na barra de baixo: o que está selecionado diz o próprio tamanho, sem abrir o Medir.
//! Um elemento dá comprimento, raio ou área; dois dão a distância. A conta é refeita só quando a
//! seleção ou o modelo muda, nunca a cada quadro.

use crate::app::App;
use crate::i18n::tr;
use crate::medir::{self, Geo, Leitura};
use crate::picking::Pick;
use eframe::egui::{self, RichText};
use fenkra_solidos::RecomputeResult;

/// Teto do produto de pedaços (triângulos ou pontos) de dois elementos. Acima dele a distância pode
/// travar a tela e fica para o comando Medir. 20 mil pares custam poucos milissegundos.
const TETO_PARES: usize = 20_000;

/// Valores mostrados ao mesmo tempo.
const NA_BARRA: usize = 2;

#[derive(Default)]
pub struct MedidaRapida {
    chave: Option<(Vec<Pick>, u64, u64)>,
    texto: Option<String>,
}

fn pedacos(g: &Geo) -> usize {
    match g {
        Geo::Ponto(_) | Geo::Reta { .. } => 1,
        Geo::Circulo { pts, .. } | Geo::Curva { pts } => pts.len(),
        Geo::Face(f) => f.tris.len(),
    }
}

/// Linhas da leitura que interessam na barra, na ordem de `rotulos`.
fn escolher(l: &Leitura, rotulos: &[&str]) -> Option<String> {
    let v: Vec<String> = rotulos
        .iter()
        .filter_map(|r| l.linhas.iter().find(|x| x.rotulo == *r))
        .take(NA_BARRA)
        .map(|x| format!("{} {}", tr(x.rotulo), crate::medir_ui::texto_valor(&x.valor)))
        .collect();
    (!v.is_empty()).then(|| v.join("  ·  "))
}

/// Texto da medida para uma seleção de um ou dois elementos.
pub fn texto(r: &RecomputeResult, picks: &[Pick]) -> Option<String> {
    let geos: Vec<Geo> = picks.iter().map(|p| medir::geo_do_pick(r, p)).collect::<Option<_>>()?;
    match geos.as_slice() {
        // o raio vem antes do comprimento: num furo é ele que se procura
        [g] => escolher(&medir::medir_item(g), &["Raio", "Comprimento", "Área", "Posição"]),
        [a, b] if pedacos(a).saturating_mul(pedacos(b)) > TETO_PARES => Some(tr("Distância: use o Medir").to_string()),
        [a, b] => {
            let l = medir::medir_entre(std::slice::from_ref(a), std::slice::from_ref(b), false);
            escolher(&l, &["Distância mínima", "Eixo a eixo", "Plano a plano", "Distância ao eixo", "Ângulo"])
        }
        _ => None,
    }
}

/// Trecho da barra de baixo. Some sem seleção, com três ou mais itens e durante um comando.
pub fn na_barra(app: &mut App, ui: &mut egui::Ui) {
    demo(app);
    if !(1..=2).contains(&app.picks.len()) || app.session.is_some() || app.sketch.is_some() || app.medir.is_some() || app.settings.bench == crate::settings::Bench::Desenho {
        return;
    }
    let chave = (app.picks.clone(), app.geracao_calculada(), app.viewport.as_ref().map_or(0, |v| v.montagens));
    if app.medida_rapida.chave.as_ref() != Some(&chave) {
        let r = if app.in_asm() { app.asm.as_ref().and_then(|s| s.view.as_ref()) } else { app.result.as_ref() };
        let t = r.and_then(|r| texto(r, &app.picks));
        app.medida_rapida = MedidaRapida { chave: Some(chave), texto: t };
    }
    let Some(t) = &app.medida_rapida.texto else { return };
    if ui.add(egui::Label::new(RichText::new(t).small().strong()).sense(egui::Sense::click())).on_hover_text(tr("Medida do que está selecionado. Clique para copiar.")).clicked() {
        ui.ctx().copy_text(t.clone());
    }
}

/// `FENKRA_DEMO_MEDIDA=1` seleciona a primeira face do primeiro corpo; `=2`, as duas primeiras.
fn demo(app: &mut App) {
    static FEITO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let Ok(n) = std::env::var("FENKRA_DEMO_MEDIDA") else { return };
    let Some(b) = app.result.as_ref().and_then(|r| r.bodies.first()) else { return };
    if FEITO.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let n = n.parse::<usize>().unwrap_or(1);
    app.picks = b.mesh.face_info.iter().take(n).enumerate().map(|(j, f)| Pick::Face { body: 0, face: j, owner: b.face_owner.get(j).copied().unwrap_or(b.collector), point: f.point.map(|v| v as f32), normal: f.dir.map(|v| v as f32) }).collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use fenkra_core::*;

    /// Caixa 40 × 20 × 5 a partir da origem, em XY.
    fn caixa() -> RecomputeResult {
        let s = |x: &str| x.to_string();
        let mut d = Document::new("caixa");
        d.add_feature(FeatureKind::Primitive(Primitive { kind: PrimKind::Caixa, plane: PlaneRef::Origin(OriginPlane::XY), a: s("40"), b: s("20"), c: s("5"), d: s("0"), op: BoolOp::Add }));
        fenkra_solidos::recompute(&d)
    }

    /// Faces da caixa com a normal em ±Z.
    fn faces_z(r: &RecomputeResult) -> Vec<Pick> {
        let m = &r.bodies[0].mesh;
        (0..m.face_info.len()).filter(|j| m.face_info[*j].dir[2].abs() > 0.99).map(|j| Pick::Face { body: 0, face: j, owner: Id(1), point: [0.; 3], normal: [0., 0., 1.] }).collect()
    }

    #[test]
    fn um_elemento_da_o_tamanho_e_dois_a_distancia() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let r = caixa();
        let z = faces_z(&r);
        assert_eq!(z.len(), 2);
        // topo: 40 × 20 = 800 mm²
        let g = medir::geo_do_pick(&r, &z[0]).unwrap();
        assert!((medir::medir_item(&g).valor("Área").unwrap() - 800.).abs() < 1e-6);
        assert!(texto(&r, &z[..1]).unwrap().contains("800"));
        // fundo ao topo: a altura, 5 mm
        assert!(texto(&r, &z).unwrap().contains(&crate::medir_ui::texto_valor(&medir::Valor::Num(5., medir::Unidade::Mm))));
        assert_eq!(texto(&r, &[]), None);
    }

    #[test]
    fn pontos_medem_sem_corpo_e_plano_nao_tem_medida() {
        let r = fenkra_solidos::recompute(&Document::new("vazio"));
        // 3-4-5
        let p = |x: f32, y: f32| Pick::CurveVtx { curve: Id(1), index: 0, pos: [x, y, 0.] };
        let g = |p: &Pick| medir::geo_do_pick(&r, p).unwrap();
        let l = medir::medir_entre(&[g(&p(0., 0.))], &[g(&p(3., 4.))], false);
        assert!((l.valor("Distância mínima").unwrap() - 5.).abs() < 1e-6);
        assert!(texto(&r, &[p(0., 0.), p(3., 4.)]).unwrap().contains('5'));
        assert_eq!(texto(&r, &[Pick::Plane(PlaneRef::Origin(OriginPlane::XY))]), None);
    }

    #[test]
    fn par_pesado_fica_para_o_medir() {
        let r = fenkra_solidos::recompute(&Document::new("vazio"));
        assert_eq!(texto(&r, &[Pick::Face { body: 0, face: 0, owner: Id(1), point: [0.; 3], normal: [0., 0., 1.] }]), None, "corpo que não existe não mede");
        let pts = |n: usize| Geo::Curva { pts: vec![[0.; 3]; n] };
        assert!(pedacos(&pts(200)) * pedacos(&pts(200)) > TETO_PARES);
        assert!(pedacos(&pts(64)) * pedacos(&pts(64)) <= TETO_PARES);
    }

    #[test]
    fn textos_com_traducao() {
        for t in ["Distância: use o Medir", "Medida do que está selecionado. Clique para copiar.", "Raio", "Comprimento", "Área", "Posição", "Distância mínima", "Eixo a eixo", "Plano a plano", "Distância ao eixo", "Ângulo"] {
            assert!(crate::i18n::tem_traducao(t), "{t}");
        }
    }
}
