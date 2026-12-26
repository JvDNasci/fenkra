// SPDX-License-Identifier: LGPL-2.1-or-later
//! B197: a análise de saída e undercut por face, no mapa de inclinação.
//!
//! O mapa de inclinação (B180) pinta ponto a ponto. Aqui a pessoa escolhe pintar por face: cada face
//! na cor da faixa do pior ângulo dela, ou na cor da classe (cavidade, núcleo, lateral, ambígua),
//! com as faces em undercut sempre na cor de erro. A conta é `fenkra_solidos::dfm_saida` sobre a
//! malha de exibição do corpo (a ordem das faces é a dela), refeita só quando o corpo, a direção ou
//! o mínimo mudam. O painel mostra a contagem de cada faixa ou classe e se a peça sai do molde.

use crate::i18n::tr;
use crate::render::{LineVertex, MeshVertex, Scene};
use crate::sup_analise::{paradas, rampa};
use eframe::egui::{self, Color32, RichText};
use fenkra_core::Id;
use fenkra_kernel::Mesh;
use fenkra_solidos::molde::{self, Particao};
use glam::Vec3;
use fenkra_solidos::dfm_geo::Classe;
use fenkra_solidos::dfm_saida::{self as saida, Analise, Faixa, Limites};
use fenkra_solidos::RecomputeResult;
use std::cell::RefCell;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Modo {
    /// ponto a ponto, no shader (B180)
    #[default]
    Pontos,
    /// cada face pela faixa do pior ângulo dela
    Faixa,
    /// cada face pela classe
    Classe,
}

#[derive(Default)]
struct Estado {
    modo: Modo,
    /// (malha, direção, mínimo) da última conta
    chave: Option<(usize, [i32; 3], i32)>,
    analise: Option<Analise>,
    /// contra-saídas da análise, da maior para a menor: face, área bloqueada e caixa dela
    presas: Vec<(usize, f64, (Vec3, Vec3))>,
    /// face escolhida na lista
    sel: Option<usize>,
    /// corpos da cena, na ordem dela, e qual é analisado
    corpos: Vec<Id>,
    corpo: usize,
    /// mostra a linha e a superfície de partição
    ver_particao: bool,
    chave_particao: Option<(usize, [i32; 3])>,
    particao: Option<Particao>,
    demo_lido: bool,
}

thread_local! {
    static ST: RefCell<Estado> = RefCell::new(Estado::default());
}

fn rgb(c: Color32) -> [f32; 3] {
    [c.r() as f32 / 255., c.g() as f32 / 255., c.b() as f32 / 255.]
}

/// Cor da faixa: as mesmas paradas do mapa ponto a ponto (destaque, ok, aviso, erro).
pub fn cor_faixa(p: &[[f32; 3]; 4], f: Faixa) -> [f32; 3] {
    rampa(
        p,
        match f {
            Faixa::Tampa => 0.,
            Faixa::Suficiente => 1. / 3.,
            Faixa::Justa => 2. / 3.,
            Faixa::SemSaida => 1.,
        },
    )
}

/// Cor da classe, só com cores do tema.
pub fn cor_classe(v: &egui::Visuals, c: Classe) -> Color32 {
    match c {
        Classe::Cavidade => crate::theme::accent(v),
        Classe::Nucleo => crate::theme::st_ok(),
        Classe::Lateral => crate::theme::st_warn(),
        Classe::Ambigua => v.weak_text_color(),
    }
}

fn nome_classe(c: Classe) -> &'static str {
    match c {
        Classe::Cavidade => "Cavidade",
        Classe::Nucleo => "Núcleo",
        Classe::Lateral => "Lateral",
        Classe::Ambigua => "Ambígua",
    }
}

const CLASSES: [Classe; 4] = [Classe::Cavidade, Classe::Nucleo, Classe::Lateral, Classe::Ambigua];

/// O que o painel pede à tela depois de desenhado.
#[derive(Default)]
pub struct Pedido {
    /// a cena precisa ser refeita
    pub mudou: bool,
    pub enquadrar: Option<(Vec3, Vec3)>,
}

/// Seção do painel do mapa de inclinação: escolha do modo e o resumo da análise.
pub fn secao(ui: &mut egui::Ui, nomes: &[(Id, String)]) -> Pedido {
    ST.with(|st| {
        let mut e = st.borrow_mut();
        let antes = (e.modo, e.corpo, e.sel, e.ver_particao);
        let enquadrar = conteudo(ui, &mut e, nomes);
        Pedido { mudou: antes != (e.modo, e.corpo, e.sel, e.ver_particao), enquadrar }
    })
}

fn conteudo(ui: &mut egui::Ui, e: &mut Estado, nomes: &[(Id, String)]) -> Option<(Vec3, Vec3)> {
    let mut enquadrar = None;
    if !e.demo_lido {
        e.demo_lido = true;
        // captura sem mouse: FENKRA_DEMO_SAIDA=faixa|classe|particao
        match std::env::var("FENKRA_DEMO_SAIDA").as_deref() {
            Ok("faixa") => e.modo = Modo::Faixa,
            Ok("classe") => e.modo = Modo::Classe,
            Ok("particao") => (e.modo, e.ver_particao) = (Modo::Faixa, true),
            _ => {}
        }
    }
    ui.separator();
    if e.corpos.len() > 1 {
        let nome = |i: usize| e.corpos.get(i).and_then(|c| nomes.iter().find(|n| n.0 == *c)).map_or_else(|| format!("{} {}", tr("Corpo"), i + 1), |n| n.1.clone());
        let mut corpo = e.corpo.min(e.corpos.len() - 1);
        egui::ComboBox::from_id_salt("saida_corpo").selected_text(nome(corpo)).show_ui(ui, |ui| {
            for i in 0..e.corpos.len() {
                ui.selectable_value(&mut corpo, i, nome(i));
            }
        }).response.on_hover_text(tr("Corpo que a análise por face e a linha de partição medem."));
        e.corpo = corpo;
    }
    linha_de_particao(ui, e);
    ui.label(RichText::new(tr("Pintar")).small());
    ui.horizontal(|ui| {
        ui.selectable_value(&mut e.modo, Modo::Pontos, tr("Ponto a ponto")).on_hover_text(tr("Cor de cada ponto pelo ângulo de saída ali."));
        ui.selectable_value(&mut e.modo, Modo::Faixa, tr("Por face")).on_hover_text(tr("Cada face na cor do pior ângulo dela: uma face curva que chega a ficar paralela à abertura fica em erro."));
        ui.selectable_value(&mut e.modo, Modo::Classe, tr("Classe")).on_hover_text(tr("Cavidade olha para a abertura, núcleo para o lado oposto, lateral fica paralela e ambígua tem parte de cada. Undercut em vermelho."));
    });
    if e.modo == Modo::Pontos {
        return enquadrar;
    }
    let Some(a) = &e.analise else {
        ui.label(RichText::new(tr("Não há corpo para analisar.")).small().weak());
        return enquadrar;
    };
    let vis = ui.visuals().clone();
    let p = paradas(&vis);
    let linha = |ui: &mut egui::Ui, cor: Color32, nome: &str, n: usize| {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(14., 10.), egui::Sense::hover());
            ui.painter().rect_filled(r, 2., cor);
            ui.label(RichText::new(format!("{n}")).small().strong());
            ui.label(RichText::new(tr(nome)).small().weak());
        });
    };
    if e.modo == Modo::Faixa {
        for f in Faixa::TODAS {
            linha(ui, crate::theme::cor_da_escala(cor_faixa(&p, f)), f.nome(), a.contar_faixa(f));
        }
    } else {
        for c in CLASSES {
            linha(ui, cor_classe(&vis, c), nome_classe(c), a.contar_classe(c));
        }
    }
    linha(ui, crate::theme::st_err(), "Em undercut", a.undercuts().count());
    let mut sel = e.sel;
    if !e.presas.is_empty() {
        ui.label(RichText::new(tr("Contra-saídas (clique para ver a face)")).small());
        egui::ScrollArea::vertical().id_salt("contra_saidas").max_height(120.).show(ui, |ui| {
            for (face, area, caixa) in &e.presas {
                let txt = format!("{} {}  ·  {} mm²", tr("Face"), face + 1, crate::app::fmt((area * 100.).round() / 100.));
                if ui.selectable_label(sel == Some(*face), RichText::new(txt).small()).on_hover_text(tr("Área da face que bate em outra parte da peça quando o molde abre.")).clicked() {
                    sel = if sel == Some(*face) { None } else { Some(*face) };
                    enquadrar = sel.map(|_| *caixa);
                }
            }
        });
    }
    let (txt, cor) = if a.moldavel() { (tr("Sai do molde nesta direção."), crate::theme::st_ok()) } else { (tr("Não sai do molde assim: pede saída ou gaveta."), crate::theme::st_warn()) };
    ui.label(RichText::new(txt).small().color(cor));
    e.sel = sel;
    enquadrar
}

/// Liga a linha de partição e diz em que altura ela ficou.
fn linha_de_particao(ui: &mut egui::Ui, e: &mut Estado) {
    ui.checkbox(&mut e.ver_particao, tr("Linha de partição")).on_hover_text(tr("Contorno onde a peça deixa de olhar para a abertura e passa a olhar para o outro lado, com a superfície que divide o molde em volta dele."));
    if !e.ver_particao || e.chave_particao.is_none() {
        return;
    }
    let mm = |x: f64| crate::app::fmt((x * 1000.).round() / 1000.);
    let (txt, cor) = match &e.particao {
        Some(Particao { altura: Some(h), .. }) => (format!("{} {} mm", tr("Plana, na altura"), mm(*h)), crate::theme::st_ok()),
        Some(p) => (format!("{} {} – {} mm", tr("Não é plana, alturas de"), mm(p.faixa.0), mm(p.faixa.1)), crate::theme::st_warn()),
        None => (tr("Não achei um contorno fechado nesta direção.").to_string(), crate::theme::st_warn()),
    };
    ui.label(RichText::new(txt).small().color(cor));
}

fn v3(p: &[f32]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}

/// Vértices (índices em `positions`) dos triângulos da face.
fn da_face(m: &Mesh, f: usize) -> &[u32] {
    let ini = m.face_ranges.get(f).copied().unwrap_or(0) as usize;
    let fim = m.face_ranges.get(f + 1).map_or(m.indices.len(), |x| *x as usize);
    m.indices.get(ini..fim).unwrap_or(&[])
}

/// Contra-saídas com a área bloqueada e a caixa de cada face, da maior para a menor.
fn listar_presas(m: &Mesh, a: &Analise) -> Vec<(usize, f64, (Vec3, Vec3))> {
    let mut v: Vec<_> = a
        .undercuts()
        .map(|f| {
            let caixa = da_face(m, f.face).iter().map(|i| v3(&m.positions[*i as usize * 3..])).fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
            (f.face, f.area_undercut, caixa)
        })
        .collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    v
}

/// Linha e superfície de partição na cena.
fn desenhar_particao(p: &Particao, m: &Mesh, v: &egui::Visuals, s: &mut Scene) {
    let linha = rgb(crate::theme::accent(v));
    for l in &p.lacos {
        let n = l.pontos.len();
        let trechos = if l.fechado { n } else { n.saturating_sub(1) };
        for i in 0..trechos {
            for q in [l.pontos[i], l.pontos[(i + 1) % n]] {
                s.overlay.push(LineVertex { pos: q.map(|x| x as f32), col: [linha[0], linha[1], linha[2], 1.] });
            }
        }
    }
    let c = rgb(crate::theme::papel_neutro());
    let (lo, hi) = m.positions.chunks_exact(3).map(v3).fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
    let nrm = p.direcao.map(|x| x as f32);
    for t in p.superficie(molde::quadro(m, p.direcao, (hi - lo).length() as f64 * 0.12)) {
        for q in t {
            s.ghost.push(MeshVertex { pos: q.map(|x| x as f32), nrm, col: [c[0], c[1], c[2], 0.35], mat: [1., 0., 1., 0.] });
        }
    }
}

/// Faces pintadas por faixa ou classe, por cima do mapa, com a contra-saída escolhida e a partição.
pub fn decorar(settings: &crate::settings::Settings, r: &RecomputeResult, v: &egui::Visuals, s: &mut Scene) {
    ST.with(|st| {
        let mut e = st.borrow_mut();
        if settings.display != crate::render::DisplayMode::Inclinacao {
            // fora da análise nada continua escolhido
            e.sel = None;
            return;
        }
        e.corpos = r.bodies.iter().map(|b| b.collector).collect();
        e.corpo = e.corpo.min(r.bodies.len().saturating_sub(1));
        let Some(b) = r.bodies.get(e.corpo) else {
            *e = Estado { modo: e.modo, ver_particao: e.ver_particao, demo_lido: e.demo_lido, ..Default::default() };
            return;
        };
        let dir = crate::sup_inclinacao::direcao_em_uso(settings).map(|x| x as f64);
        let minimo = settings.incl_min.max(0.1) as f64;
        let m = &b.mesh;
        let malha = m.positions.as_ptr() as usize ^ m.indices.len();
        // centésimos de milésimo: uma direção digitada muda o mapa por frações de grau
        let fina = dir.map(|x| (x * 1e5).round() as i32);
        if e.ver_particao {
            if e.chave_particao != Some((malha, fina)) {
                e.particao = molde::unitaria(dir).ok().and_then(|d| molde::particao(m, d));
                e.chave_particao = Some((malha, fina));
            }
            if let Some(p) = &e.particao {
                desenhar_particao(p, m, v, s);
            }
        }
        if e.modo == Modo::Pontos {
            return;
        }
        let chave = (malha, fina, (minimo * 100.).round() as i32);
        if e.chave != Some(chave) {
            e.analise = saida::analisar_malha(m, dir, Limites { saida_min: minimo, undercut_max: 0. });
            e.presas = e.analise.as_ref().map(|a| listar_presas(m, a)).unwrap_or_default();
            e.sel = None;
            e.chave = Some(chave);
        }
        let Some(a) = &e.analise else { return };
        let p = paradas(v);
        for f in &a.faces {
            let c = if a.em_undercut(f) {
                rgb(crate::theme::st_err())
            } else if e.modo == Modo::Faixa {
                cor_faixa(&p, a.faixa(f))
            } else {
                rgb(cor_classe(v, f.classe))
            };
            for &vi in da_face(m, f.face) {
                let k = vi as usize * 3;
                s.ghost.push(MeshVertex { pos: [m.positions[k], m.positions[k + 1], m.positions[k + 2]], nrm: [m.normals[k], m.normals[k + 1], m.normals[k + 2]], col: [c[0], c[1], c[2], 0.97], mat: [1., 0., 1., 0.] });
            }
        }
        // a face escolhida na lista aparece pelo contorno, por cima de tudo
        let Some(face) = e.sel else { return };
        let c = rgb(crate::theme::accent(v));
        for (i, _) in m.edge_faces.iter().enumerate().filter(|(_, f)| f.contains(&(face as u32))) {
            let ini = m.edge_ranges.get(i).copied().unwrap_or(0) as usize;
            let fim = m.edge_ranges.get(i + 1).map_or(m.edges.len() / 6, |x| *x as usize);
            for p in m.edges.get(ini * 6..fim * 6).unwrap_or(&[]).chunks_exact(3) {
                s.overlay.push(LineVertex { pos: [p[0], p[1], p[2]], col: [c[0], c[1], c[2], 1.] });
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faixas_usam_as_paradas_do_mapa() {
        let p = [[0., 0., 0.], [0.25, 0., 0.], [0.5, 0., 0.], [1., 0., 0.]];
        assert_eq!(cor_faixa(&p, Faixa::Tampa), p[0]);
        assert_eq!(cor_faixa(&p, Faixa::SemSaida), p[3]);
        // as quatro faixas são distintas
        let v: Vec<_> = Faixa::TODAS.iter().map(|f| cor_faixa(&p, *f)).collect();
        for i in 0..4 {
            for j in i + 1..4 {
                assert_ne!(v[i], v[j]);
            }
        }
    }

    #[test]
    fn classes_tem_cores_distintas_no_tema_escuro() {
        let v = egui::Visuals::dark();
        let c: Vec<_> = CLASSES.iter().map(|x| cor_classe(&v, *x)).collect();
        for i in 0..4 {
            for j in i + 1..4 {
                assert_ne!(c[i], c[j], "{i} {j}");
            }
        }
    }

    /// Bloco 30 x 20 x 20 com furo lateral de 6 mm: as contra-saídas saem da maior para a menor e a
    /// caixa de cada uma fica dentro do furo.
    #[test]
    fn contra_saidas_listadas_com_a_caixa_da_face() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let bloco = fenkra_kernel::Shape::box_tool([0.; 3], [1., 0., 0.], [0., 0., 1.], [30., 20., 20.]).unwrap();
        let furo = fenkra_kernel::Shape::hole_tool([-1., 10., 10.], [1., 0., 0.], 6., 32., fenkra_kernel::HoleShape::Simple).unwrap();
        let m = bloco.boolean(&furo, fenkra_kernel::Bool::Cut).unwrap().mesh_angle(0.02, 0.2).unwrap();
        let a = saida::analisar_malha(&m, [0., 0., 1.], Limites::default()).unwrap();
        let l = listar_presas(&m, &a);
        assert!(!l.is_empty());
        assert!(l.windows(2).all(|w| w[0].1 >= w[1].1));
        // furo de raio 3 no centro (10, 10): y e z de 7 a 13
        for (_, _, (lo, hi)) in &l {
            assert!(lo.y > 6.9 && hi.y < 13.1 && lo.z > 6.9 && hi.z < 13.1, "{lo} {hi}");
        }
    }
}
