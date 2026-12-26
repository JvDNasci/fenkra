// SPDX-License-Identifier: LGPL-2.1-or-later
//! Peça de exemplo da bancada CAM, usada pelo curso, pelas capturas sem mouse (`FENKRA_DEMO_CAM`) e pela
//! gravação das animações das dicas.

use crate::app::App;
use crate::cam_ui::{com, Estado, Etapa};
use fenkra_cam::biblioteca::Biblioteca;
use fenkra_core::cam::*;
use fenkra_core::sketch::Curve;
use fenkra_core::*;

pub const NOME: &str = "Placa para usinar";

/// Como deixar a simulação quando o cálculo da demonstração chegar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pose {
    /// fração do tempo total
    Em(f64),
    Batida,
    Comparar,
}

impl Pose {
    pub fn aplicar(self, e: &mut Estado) {
        let Some(p) = e.programa.clone() else { return };
        e.rep.tocando = false;
        match self {
            Pose::Em(k) => e.ir(k * p.simulacao.duracao()),
            Pose::Batida => e.ir(p.eventos.first().map_or(0., |x| x.t + 1e-4)),
            Pose::Comparar => {
                e.ir(f64::MAX);
                e.rep.comparar = true;
            }
        }
    }
}

const PLANO: PlaneRef = PlaneRef::Origin(OriginPlane::XY);

fn retangulos(d: &mut Document, z: f64, rs: &[[f64; 4]]) -> Id {
    let mut data = SketchData::default();
    let mut al = || d.alloc();
    for r in rs {
        data.add_rect(&mut al, [r[0], r[1]], [r[2], r[3]], false);
    }
    let plane = if z == 0. { PLANO } else { PlaneRef::Datum(d.add_offset_plane(PLANO, &z.to_string())) };
    d.add_feature(FeatureKind::Sketch(Sketch { plane, data }))
}

fn extrusao(sketch: Id, op: BoolOp, dist: &str, reverse: bool) -> FeatureKind {
    FeatureKind::Extrude(Extrude { sketch, op, extent: Extent::Blind(dist.into()), reverse, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() })
}

/// Placa de 100 × 70 × 12 com bolsão de 60 × 40 × 5, ilha no meio e quatro furos de 8.
pub fn placa() -> Document {
    let mut d = Document::new(NOME);
    let a = retangulos(&mut d, 0., &[[0., 0., 100., 70.]]);
    d.add_feature(extrusao(a, BoolOp::Add, "12", false));
    let b = retangulos(&mut d, 12., &[[20., 15., 80., 55.], [42., 28., 58., 42.]]);
    d.add_feature(extrusao(b, BoolOp::Cut, "5", false));
    let mut data = SketchData::default();
    let mut al = || d.alloc();
    for c in [[10., 10.], [90., 10.], [90., 60.], [10., 60.]] {
        let p = data.add_point(&mut al, c[0], c[1]);
        data.add_curve(&mut al, Curve::Point { p }, false);
    }
    // o sketch está na face de baixo: o furo entra na placa no sentido inverso
    let s = d.add_feature(FeatureKind::Sketch(Sketch { plane: PLANO, data }));
    d.add_feature(FeatureKind::Hole(Hole { sketch: s, kind: HoleKind::Simples, diameter: "8".into(), depth: Extent::ThroughAll, thread: None, thread_modeled: false, standard: None, points: vec![], dir: None, reverse: true, tip: None, taper: "0".into(), left_hand: false, extra: Default::default() }));
    d
}

/// Operações da peça de exemplo, com as faces achadas na peça calculada.
pub fn operacoes(d: &Document) -> Cam {
    let r = fenkra_solidos::recompute(d);
    let mut c = Cam::default();
    let Some(b) = fenkra_solidos::cam_geo::corpo(&r, None) else { return c };
    let l = Biblioteca::default();
    c.maquina = l.maquinas[0].clone();
    c.pos = l.pos[0].clone();
    c.preparo.coletor = Some(b.collector);
    let face = |quer: &dyn Fn(&fenkra_kernel::FaceInfo) -> bool| b.mesh.face_info.iter().position(quer).map(|f| AlvoCam::Face { coletor: b.collector, chave: b.face_key(f), ponto: b.mesh.face_info[f].point });
    let plana = |z: f64| face(&move |f| f.kind == 0 && f.dir[2].abs() > 0.99 && (f.point[2] - z).abs() < 1e-3);
    let fer = |n: usize| {
        let mut f = l.ferramentas[n].clone();
        f.corte.rpm = f.corte.rpm.max(c.maquina.rpm_min);
        f
    };
    let furos = face(&|f| f.kind == 1).map(|a| fenkra_solidos::cam_geo::furos_iguais(&r, &a)).unwrap_or_default();
    let ops = [
        ("Faceamento 1", TipoOp::Faceamento { ao_longo_de_y: false }, fer(2), vec![]),
        ("Bolsão 1", TipoOp::Bolsao, fer(0), plana(7.).into_iter().collect()),
        ("Furação 1", TipoOp::Furacao { bicada: Some(4.), ponta_alem: false }, fer(4), furos),
        ("Contorno 1", TipoOp::Contorno { lado: Lado::Automatico, aneis: Aneis::Externo }, fer(0), plana(0.).into_iter().collect()),
    ];
    for (i, (n, t, f, a)) in ops.into_iter().enumerate() {
        c.operacoes.push(Operacao { alvos: a, ..Operacao::nova(i as u32 + 1, crate::i18n::tr(n), t, f) });
    }
    c
}

pub const LOMBADA: &str = "Lombada para usinar";

/// Bloco de 60 × 40 × 10 com o topo em arco de cilindro de raio 50, 10 mm mais alto no meio.
pub fn lombada() -> Document {
    let mut d = Document::new(LOMBADA);
    let mut data = SketchData::default();
    {
        let mut al = || d.alloc();
        // esboço no plano XZ: X para a direita e Z para cima; corda de 60 e flecha de 10 dão raio 50
        let p: Vec<Id> = [[0., 0.], [60., 0.], [60., 10.], [0., 10.], [30., -30.]].iter().map(|q: &[f64; 2]| data.add_point(&mut al, q[0], q[1])).collect();
        for (a, b) in [(0, 1), (1, 2), (3, 0)] {
            data.add_curve(&mut al, Curve::Line { a: p[a], b: p[b] }, false);
        }
        data.add_curve(&mut al, Curve::Arc { c: p[4], s: p[2], e: p[3] }, false);
    }
    let s = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XZ), data }));
    d.add_feature(extrusao(s, BoolOp::Add, "40", false));
    d
}

/// Superfície 3D na face curva da lombada, com 1 mm de sobra em cima.
pub fn da_lombada(d: &Document) -> Cam {
    let r = fenkra_solidos::recompute(d);
    let mut c = Cam::default();
    let Some(b) = fenkra_solidos::cam_geo::corpo(&r, None) else { return c };
    let l = Biblioteca::default();
    c.maquina = l.maquinas[0].clone();
    c.pos = l.pos[0].clone();
    c.preparo.coletor = Some(b.collector);
    let curva = b.mesh.face_info.iter().position(|f| f.kind == 1).map(|f| AlvoCam::Face { coletor: b.collector, chave: b.face_key(f), ponto: b.mesh.face_info[f].point });
    let f = l.ferramentas.iter().find(|f| f.tipo == TipoFerramenta::Esferica).cloned().unwrap_or_default();
    let t = TipoOp::Superficie { crista: 0.05, ao_longo_de_y: false, camadas: true };
    c.operacoes.push(Operacao { alvos: curva.into_iter().collect(), ..Operacao::nova(1, &format!("{} 1", crate::i18n::tr("Superfície 3D")), t, f) });
    c
}

/// Só o corte a laser do contorno e dos furos.
fn laser(c: &mut Cam) {
    let l = Biblioteca::default();
    c.maquina = l.maquinas[2].clone();
    let alvo = c.operacoes[3].alvos.clone();
    c.operacoes = vec![Operacao { alvos: alvo, ..Operacao::nova(1, crate::i18n::tr("Corte 2D 1"), TipoOp::Contorno { lado: Lado::Automatico, aneis: Aneis::Todos }, l.ferramentas[5].clone()) }];
}

/// Mostra a peça de exemplo numa etapa. Usado nas capturas e nas animações.
pub fn abrir(app: &mut App, modo: &str) {
    if crate::torno_ui::demo(app, modo) {
        return;
    }
    let mut d = if modo == "superficie" { lombada() } else { placa() };
    if modo == "superficie" {
        d.cam = Some(da_lombada(&d));
    } else if modo != "vazio" {
        let mut c = operacoes(&d);
        match modo {
            "laser" => laser(&mut c),
            // porta-ferramenta perto demais da ponta: bate na borda do bolsão
            "erro" => (c.operacoes[1].ferramenta.balanco, c.operacoes[1].ferramenta.corte_util) = (4., 4.),
            _ => {}
        }
        // cada animação mostra só a operação do comando
        let so = |c: &mut Cam, i: usize| c.operacoes = vec![c.operacoes[i].clone()];
        match modo {
            "facear" => so(&mut c, 0),
            "bolsao" => so(&mut c, 1),
            "furar" => so(&mut c, 2),
            "contorno" => so(&mut c, 3),
            _ => {}
        }
        d.cam = Some(c);
    }
    app.load_doc_pub(d, None);
    app.started = true;
    app.settings.bench = crate::settings::Bench::Cam;
    com(|e| {
        *e = Estado::default();
        e.aberto = true;
        e.op = Some(if modo == "superficie" { 1 } else { 2 });
        e.etapa = match modo {
            "preparo" => Etapa::Preparo,
            "operacoes" | "vazio" => Etapa::Operacoes,
            "gcode" => Etapa::Gcode,
            _ => Etapa::Simular,
        };
        e.demo = Some(match modo {
            "erro" => Pose::Batida,
            "comparar" => Pose::Comparar,
            _ => Pose::Em(0.55),
        });
    });
}

/// Modo de `abrir` para um caso de roteiro de mídia (`cam_bolsao`, `cam_simular`…).
pub fn caso(nome: &str) -> Option<&'static str> {
    ["preparo", "facear", "contorno", "bolsao", "furar", "laser", "superficie", "tornear", "simular", "gcode"].into_iter().find(|m| nome.strip_prefix("cam_") == Some(m))
}

/// Deixa a bancada no ponto `u` (0 a 1) da animação da dica: a peça antes, a ação e o resultado.
/// Devolve se já dá para fotografar.
pub fn quadro(app: &mut App, nome: &str, u: f64) -> bool {
    app.scene_dirty = true;
    if nome == "cam_tornear" {
        return crate::torno_ui::quadro(u);
    }
    if nome == "cam_preparo" {
        // o bloco cresce em volta da peça
        let k = (1.4 * u).min(1.);
        if let Some(c) = app.open.doc.cam.as_mut() {
            c.preparo.sobra = [6., 6., 6., 6., 0., 4.].map(|v: f64| (v * k * 10.).round() / 10.);
        }
        com(|e| e.etapa = Etapa::Preparo);
        return true;
    }
    com(|e| {
        if !e.em_dia() {
            return false;
        }
        let Some(p) = e.programa.clone() else { return false };
        // antes: a peça e a face escolhida; ação: a ferramenta corta; resultado: o corte pronto
        let (ini, fim) = if nome == "cam_simular" { (0., 0.75) } else { (0.18, 0.86) };
        e.rep.tocando = false;
        e.rep.rapidos = nome != "cam_simular";
        e.rep.comparar = false;
        if u < ini {
            e.op = p.assinaturas.first().map(|a| a.0);
            e.etapa = Etapa::Operacoes;
            return true;
        }
        e.etapa = Etapa::Simular;
        e.rep.ferramenta = u < fim;
        e.ir((u - ini) / (fim - ini) * p.simulacao.duracao());
        if u >= fim {
            match nome {
                "cam_simular" => e.rep.comparar = true,
                "cam_gcode" => e.etapa = Etapa::Gcode,
                _ => {}
            }
        }
        true
    })
}

/// Programa do exemplo com o porta-ferramenta curto demais, para os testes do painel.
#[cfg(test)]
pub fn programa_com_erro() -> fenkra_cam::Programa {
    let mut d = placa();
    let mut c = operacoes(&d);
    (c.operacoes[1].ferramenta.balanco, c.operacoes[1].ferramenta.corte_util) = (4., 4.);
    d.cam = Some(c);
    tests::calcular(&d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fenkra_cam::{Caixa, MalhaPeca, Programa, Situacao};

    /// O mesmo caminho do painel, sem janela: sólido, faces por chave, malha fina e cálculo.
    pub fn calcular(d: &Document) -> Programa {
        let r = fenkra_solidos::recompute(d);
        let cam = d.cam.clone().unwrap();
        let b = fenkra_solidos::cam_geo::corpo(&r, cam.preparo.coletor).unwrap();
        let [min, max] = fenkra_solidos::cam_geo::caixa(b).unwrap();
        let alvos = cam.operacoes.iter().map(|o| (o.id, fenkra_solidos::cam_geo::da_operacao(&r, o))).collect();
        let s = Situacao { nome: d.name.clone(), caixa: Caixa { min, max }, impressao: fenkra_solidos::cam_geo::impressao(b), alvos, cam };
        let corpos = fenkra_solidos::corpo_malha::corpos_coloridos(d, 0.01, 0.2).unwrap();
        let tris = corpos.iter().flat_map(|c| &c.partes).flat_map(|(m, _)| m.tris.iter().map(|t| t.map(|i| m.pos[i as usize]))).collect();
        fenkra_cam::calcular(&s, &MalhaPeca { tris, desvio: 0.01 }, &|| false).unwrap()
    }

    #[test]
    fn placa_tem_o_volume_da_conta() {
        if !fenkra_kernel::AVAILABLE {
            return; // sem o OpenCASCADE não há sólido para conferir
        }
        // 100·70·12 = 84000; bolsão (60·40 − 16·14)·5 = 10880; quatro furos π·4²·12 = 2412,74
        let r = fenkra_solidos::recompute(&placa());
        let v: f64 = r.bodies.iter().map(|b| b.mass.volume).sum();
        assert!((v - (84000. - 10880. - 4. * std::f64::consts::PI * 16. * 12.)).abs() < 0.5, "{v}");
    }

    #[test]
    fn lombada_acabada_com_esfera_confere_com_o_modelo() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let mut d = lombada();
        let r = fenkra_solidos::recompute(&d);
        let b = fenkra_solidos::cam_geo::corpo(&r, None).unwrap();
        // segmento de círculo de raio 50 e corda 60: 50²·asen(0,6) − 30·40 = 408,75; (600 + 408,75)·40 = 40350
        let quer = (600. + 2500. * 0.6_f64.asin() - 1200.) * 40.;
        assert!((b.mass.volume - quer).abs() < 0.5, "{} x {quer}", b.mass.volume);
        let [lo, hi] = fenkra_solidos::cam_geo::caixa(b).unwrap();
        assert!((hi[2] - 20.).abs() < 0.02 && lo[2].abs() < 1e-6 && (hi[0] - lo[0] - 60.).abs() < 1e-3 && (hi[1] - lo[1] - 40.).abs() < 1e-3, "{lo:?} {hi:?}");
        d.cam = Some(da_lombada(&d));
        assert_eq!(d.cam.as_ref().unwrap().operacoes[0].alvos.len(), 1, "a face curva foi achada");
        let p = calcular(&d);
        assert_eq!(p.graves().map(|x| x.mensagem(|t| t)).collect::<Vec<_>>(), Vec::<String>::new());
        assert_eq!(p.comparacao.invasao, 0.);
        assert!(p.comparacao.sobra_max < 0.1, "{}", p.comparacao.sobra_max);
        // salvar e abrir guarda a operação
        let s = serde_json::to_string(&d).unwrap();
        assert_eq!(serde_json::from_str::<Document>(&s).unwrap(), d);
        // virada para baixo, a face curva não recebe a ferramenta
        d.cam.as_mut().unwrap().preparo.eixo = EixoFerramenta::ZMenos;
        assert!(calcular(&d).graves().any(|x| x.codigo == fenkra_cam::Codigo::Alvo));
    }

    #[test]
    fn placa_usinada_confere_com_o_modelo() {
        if !fenkra_kernel::AVAILABLE {
            return; // sem o OpenCASCADE não há sólido para conferir
        }
        let mut d = placa();
        d.cam = Some(operacoes(&d));
        assert_eq!(d.cam.as_ref().unwrap().operacoes[2].alvos.len(), 4, "quatro furos iguais");
        let p = calcular(&d);
        assert_eq!(p.graves().map(|x| x.mensagem(|t| t)).collect::<Vec<_>>(), Vec::<String>::new());
        assert_eq!(p.comparacao.invasao, 0.);
        // sobra só nos quatro cantos do bolsão, onde a fresa redonda não chega: raio 3, fundo 5
        assert!(p.comparacao.sobra < 4. * 3. * 3. * (1. - std::f64::consts::PI / 4.) * 5. + 20., "{}", p.comparacao.sobra);
        assert!(p.eventos.is_empty());
    }

    #[test]
    fn suporte_curto_bate_e_vira_evento_no_tempo() {
        if !fenkra_kernel::AVAILABLE {
            return; // sem o OpenCASCADE não há sólido para conferir
        }
        let p = programa_com_erro();
        assert!(p.problemas.iter().any(|x| x.codigo == fenkra_cam::Codigo::CaboNoMaterial && x.op == Some(2)));
        assert!(!p.eventos.is_empty());
    }

    #[test]
    fn laser_da_placa_nao_tem_erro_grave() {
        if !fenkra_kernel::AVAILABLE {
            return; // sem o OpenCASCADE não há sólido para conferir
        }
        let mut d = placa();
        let mut c = operacoes(&d);
        laser(&mut c);
        d.cam = Some(c);
        let p = calcular(&d);
        assert_eq!(p.graves().map(|x| x.mensagem(|t| t)).collect::<Vec<_>>(), Vec::<String>::new());
    }
}
