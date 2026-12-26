// SPDX-License-Identifier: LGPL-2.1-or-later
//! B500: comando que falha oferece a correção na própria janela.
//!
//! As mensagens do cálculo já trazem a medida que resolve (o maior raio que o kernel aceitou, a menor
//! dimensão do corpo). Aqui a medida vira um botão que muda o campo. Os testes rodam o cálculo de
//! verdade: se a mensagem mudar, eles quebram.

use crate::i18n::tr;
use fenkra_core::{EdgeMode, EdgeSel, FeatureKind};
use fenkra_solidos::filete_falha;

pub struct Correcao {
    pub rotulo: String,
    /// o comando com o campo já corrigido
    pub novo: FeatureKind,
    /// arestas com problema (pontos médios), que acendem no 3D enquanto a correção é oferecida
    pub arestas: Vec<[f64; 3]>,
}

impl Correcao {
    fn nova(rotulo: String, novo: FeatureKind) -> Self {
        Correcao { rotulo, novo, arestas: vec![] }
    }
}

/// Tira da lista as arestas nas posições `fora`, com a chave e a inversão de cada uma.
fn sem_arestas(o: &mut fenkra_core::EdgeOp, fora: &[usize]) {
    fn tira<T>(v: &mut Vec<T>, fora: &[usize]) {
        let mut i = 0;
        v.retain(|_| {
            i += 1;
            !fora.contains(&(i - 1))
        });
    }
    if let EdgeSel::Edges(m) = &mut o.edges {
        tira(m, fora);
        tira(&mut o.keys, fora);
        tira(&mut o.extra.flips, fora);
    }
}

/// Número que vem logo depois de `marca`.
fn numero_depois(msg: &str, marca: &str) -> Option<f64> {
    let resto = &msg[msg.find(marca)? + marca.len()..];
    let fim = resto.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(resto.len());
    resto[..fim].trim_end_matches('.').parse().ok()
}

/// Duas casas, para baixo: a sugestão nunca passa do limite.
fn para_baixo(x: f64) -> f64 {
    (x * 100.).floor() / 100.
}

fn numero(campo: &str) -> Option<f64> {
    campo.trim().replace(',', ".").parse().ok()
}

fn rotulo(texto: &str, v: f64) -> String {
    format!("{} {} mm", tr(texto), crate::app::fmt(v))
}

/// Correções prováveis para o comando `kind` que falhou com `msg`. Vazio quando não há o que propor.
pub fn correcoes(kind: &FeatureKind, msg: &str) -> Vec<Correcao> {
    let mut out = vec![];
    match kind {
        FeatureKind::Fillet(o) | FeatureKind::Chamfer(o) => {
            let chanfro = matches!(kind, FeatureKind::Chamfer(_));
            let com = |f: &dyn Fn(&mut fenkra_core::EdgeOp)| {
                let mut o = o.clone();
                f(&mut o);
                if chanfro {
                    FeatureKind::Chamfer(o)
                } else {
                    FeatureKind::Fillet(o)
                }
            };
            if msg.contains("fora de (0°, 90°)") {
                out.push(Correcao::nova(tr("Usar ângulo de 45°").to_string(), com(&|o| o.mode = EdgeMode::DistAngle("45".into()))));
            }
            // nos modos com duas medidas não dá para saber qual delas passou do limite
            let cabe = numero_depois(msg, "que cabe nesta seleção é ≈").filter(|_| matches!(o.mode, EdgeMode::Constant | EdgeMode::FaceFace(..))).map(|x| para_baixo(x * 0.99)).filter(|x| *x > 0.);
            if let Some(v) = cabe {
                let texto = if chanfro { "Reduzir a distância para" } else { "Reduzir o raio para" };
                out.push(Correcao::nova(rotulo(texto, v), com(&|o| o.value = format!("{v}"))));
            }
            if filete_falha::manter_resolve(msg) {
                out.push(Correcao::nova(tr("Ligar Manter recursos").to_string(), com(&|o| o.extra.manter = true)));
            }
            let culpadas = filete_falha::arestas_culpadas(msg);
            if let EdgeSel::Edges(m) = &o.edges {
                let arestas: Vec<_> = culpadas.iter().filter_map(|i| m.get(*i).copied()).collect();
                // nunca deixa a lista vazia, que é outro comando
                if !arestas.is_empty() && arestas.len() < m.len() {
                    let rotulo = format!("{} ({})", tr("Tirar as arestas destacadas da escolha"), arestas.len());
                    out.push(Correcao { rotulo, novo: com(&|o| sem_arestas(o, &culpadas)), arestas });
                }
            }
            if let (Some(i @ 1..=2), EdgeMode::FullRound { .. }) = (filete_falha::face_do_meio(msg), &o.mode) {
                out.push(Correcao::nova(
                    tr("Trocar a ordem das faces").to_string(),
                    com(&|o| {
                        if let EdgeMode::FullRound { mid, a, b } = &mut o.mode {
                            std::mem::swap(mid, if i == 1 { a } else { b });
                        }
                        // a chave de cada face anda junto com o ponto
                        if o.extra.face_keys.len() == 3 {
                            o.extra.face_keys.swap(0, i);
                        } else {
                            o.extra.face_keys.clear();
                        }
                    }),
                ));
            }
            if msg.contains("nem um valor pequeno funciona") {
                if let Some(novo) = crate::continuar::sem_escolha(kind) {
                    out.push(Correcao::nova(tr("Limpar a escolha de arestas").to_string(), novo));
                }
            }
        }
        FeatureKind::Shell(s) if msg.contains("grande demais para a peça") => {
            // a parede dos dois lados precisa caber com folga: um quarto da menor dimensão
            let v = match numero_depois(msg, "a menor dimensão do corpo é ") {
                Some(menor) => Some(para_baixo(menor * 0.25)),
                None => numero(&s.thickness).map(|t| para_baixo(t / 2.)),
            };
            if let Some(v) = v.filter(|v| *v > 0.) {
                let mut s = s.clone();
                s.thickness = format!("{v}");
                out.push(Correcao::nova(rotulo("Reduzir a espessura para", v), FeatureKind::Shell(s)));
            }
        }
        FeatureKind::SmCornerClose(c) if msg.contains("aumente a folga") => {
            let v = numero(&c.gap).filter(|g| *g > 0.).map_or(1., |g| g * 2.);
            let mut c = c.clone();
            c.gap = format!("{v}");
            out.push(Correcao::nova(rotulo("Aumentar a folga para", v), FeatureKind::SmCornerClose(c)));
        }
        _ => {}
    }
    out
}

/// Textos novos (inglês), somados à tabela de `i18n.rs`.
pub static TEXTOS: &[(&str, &str)] = &[
    ("Usar ângulo de 45°", "Use a 45° angle"),
    ("Reduzir a distância para", "Reduce the distance to"),
    ("Reduzir o raio para", "Reduce the radius to"),
    ("Limpar a escolha de arestas", "Clear the edge selection"),
    ("Reduzir a espessura para", "Reduce the thickness to"),
    ("Aumentar a folga para", "Increase the gap to"),
];

#[cfg(test)]
mod testes {
    use super::*;
    use fenkra_core::*;
    use fenkra_solidos::{recompute, Status};

    /// Bloco de 40 × 30 × 20 (volume 24000) com o comando `k` em cima.
    fn bloco_com(k: FeatureKind) -> (Document, Id) {
        let mut d = Document::new("bloco");
        let mut dados = SketchData::default();
        dados.add_rect(&mut || d.alloc(), [-20., -15.], [20., 15.], false);
        let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data: dados }));
        d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind("20".into()), reverse: false, taper: "0".into(), thin: None, thin_side: 0, dir: None, ends: Default::default() }));
        let id = d.add_feature(k);
        (d, id)
    }

    /// Falha, aplica a primeira correção e devolve o comando corrigido e o volume.
    fn corrige(k: FeatureKind) -> (FeatureKind, f64) {
        let (mut d, id) = bloco_com(k.clone());
        let r = recompute(&d);
        let Some(Status::Error(msg)) = r.status.get(&id) else { panic!("devia falhar: {:?}", r.status.get(&id)) };
        let novo = correcoes(&k, msg).into_iter().next().unwrap_or_else(|| panic!("sem correção para: {msg}")).novo;
        d.feature_mut(id).unwrap().kind = novo.clone();
        let r = recompute(&d);
        assert!(matches!(r.status.get(&id), Some(Status::Ok | Status::Warning(_))), "{:?}", r.status.get(&id));
        (novo, r.bodies.iter().map(|b| b.mass.volume).sum())
    }

    fn aresta(v: &str) -> EdgeOp {
        EdgeOp { value: v.into(), edges: EdgeSel::Edges(vec![[0., -15., 20.]]), mode: EdgeMode::Constant, prop: Default::default(), keys: vec![], extra: Default::default() }
    }

    #[test]
    fn chanfro_grande_demais_reduz_a_distancia() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let (novo, v) = corrige(FeatureKind::Chamfer(aresta("50")));
        let FeatureKind::Chamfer(o) = novo else { panic!() };
        let d: f64 = o.value.parse().unwrap();
        // prisma triangular d²/2 ao longo dos 40 mm
        assert!((v - (24000. - d * d / 2. * 40.)).abs() < 1., "{v} com d = {d}");
    }

    #[test]
    fn casca_grossa_demais_reduz_a_espessura() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let k = FeatureKind::Shell(Shell { espessuras: vec![], faces: vec![[0., 0., 20.]], thickness: "50".into(), outward: false, face_keys: vec![], closed: false, regras: vec![] });
        let (novo, v) = corrige(k);
        let FeatureKind::Shell(s) = novo else { panic!() };
        // um quarto da menor dimensão (20): parede 5; 24000 - 30 × 20 × 15 = 15000
        assert_eq!(s.thickness, "5");
        assert!((v - 15000.).abs() < 1., "{v}");
    }

    fn filete(v: &str, edges: EdgeSel, mode: EdgeMode) -> FeatureKind {
        FeatureKind::Fillet(EdgeOp { value: v.into(), edges, mode, prop: Default::default(), keys: vec![], extra: Default::default() })
    }

    /// Bloco de 40 × 30 × 20 (24000) e, solto ao lado, uma lâmina de 4 × 30 × 20 (2400) no mesmo corpo.
    /// Raio 8: cabe no bloco e não cabe no topo de 4 mm da lâmina.
    #[test]
    fn a_aresta_que_nao_aceita_o_raio_e_destacada_e_sai_da_lista() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let mut d = Document::new("lamina");
        let mut dados = SketchData::default();
        dados.add_rect(&mut || d.alloc(), [-20., -15.], [20., 15.], false);
        dados.add_rect(&mut || d.alloc(), [60., -15.], [64., 15.], false);
        let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data: dados }));
        d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind("20".into()), reverse: false, taper: "0".into(), thin: None, thin_side: 0, dir: None, ends: Default::default() }));
        let (boa, ruim) = ([0., -15., 20.], [60., 0., 20.]);
        let k = filete("8", EdgeSel::Edges(vec![boa, ruim]), EdgeMode::Constant);
        let id = d.add_feature(k);
        let r = recompute(&d);
        let Some(Status::Error(msg)) = r.status.get(&id) else { panic!("{:?}", r.status.get(&id)) };
        let kind = d.feature(id).unwrap().kind.clone();
        let c = correcoes(&kind, msg).into_iter().find(|c| !c.arestas.is_empty()).unwrap_or_else(|| panic!("{msg}"));
        assert_eq!(c.arestas, vec![ruim]);
        assert!(matches!(&c.novo, FeatureKind::Fillet(o) if matches!(&o.edges, EdgeSel::Edges(m) if *m == vec![boa])));
        d.feature_mut(id).unwrap().kind = c.novo;
        let r = recompute(&d);
        assert_eq!(r.status.get(&id), Some(&Status::Ok));
        let v: f64 = r.bodies.iter().map(|b| b.mass.volume).sum();
        let esperado = 26400. - (1. - std::f64::consts::FRAC_PI_4) * 64. * 40.;
        assert!((v - esperado).abs() < 0.01, "{v} != {esperado}");
    }

    /// Topo de 30 mm entre as laterais y = -15 e y = 15: a meia-cana tem raio 15 e tira
    /// (30·15 − π·15²/2) · 40 dos 24000.
    #[test]
    fn faces_fora_de_ordem_no_arredondamento_completo_sao_trocadas() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let (topo, a, b) = ([0., 0., 20.], [0., -15., 10.], [0., 15., 10.]);
        let k = filete("1", EdgeSel::AllOfBody, EdgeMode::FullRound { mid: a, a: topo, b });
        let (novo, v) = corrige(k);
        assert!(matches!(&novo, FeatureKind::Fillet(o) if o.mode == EdgeMode::FullRound { mid: topo, a, b }));
        let esperado = 24000. - (450. - std::f64::consts::PI * 112.5) * 40.;
        assert!((v - esperado).abs() < 0.05, "{v} != {esperado}");
    }

    #[test]
    fn filete_entre_faces_grande_demais_reduz_o_raio() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let k = filete("50", EdgeSel::AllOfBody, EdgeMode::FaceFace([0., 0., 20.], [0., -15., 10.]));
        let (novo, v) = corrige(k);
        let FeatureKind::Fillet(o) = novo else { panic!() };
        let r: f64 = o.value.parse().unwrap();
        // uma aresta de 40 mm: sai (1 − π/4) r² da seção
        assert!((v - (24000. - (1. - std::f64::consts::FRAC_PI_4) * r * r * 40.)).abs() < 1., "{v} com r = {r}");
    }

    #[test]
    fn tirar_aresta_leva_a_chave_e_a_inversao_dela() {
        let mut o = aresta("1");
        o.edges = EdgeSel::Edges(vec![[1.; 3], [2.; 3], [3.; 3]]);
        o.keys = vec![None, None, None];
        o.extra.flips = vec![false, true, false];
        sem_arestas(&mut o, &[0, 2]);
        assert!(matches!(&o.edges, EdgeSel::Edges(m) if *m == vec![[2.; 3]]));
        assert_eq!((o.keys.len(), o.extra.flips), (1, vec![true]));
    }

    #[test]
    fn le_a_medida_da_mensagem() {
        assert_eq!(numero_depois("o maior raio que cabe nesta seleção é ≈2.5 (x)", "é ≈"), Some(2.5));
        assert_eq!(numero_depois("a menor dimensão do corpo é 20.", "corpo é "), Some(20.));
        assert!(correcoes(&FeatureKind::Chamfer(aresta("1")), "outra falha").is_empty());
    }
}
