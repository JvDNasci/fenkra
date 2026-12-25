// SPDX-License-Identifier: LGPL-2.1-or-later
//! Montagens pequenas para ver e testar comandos da Montagem sem mouse (`FENKRA_DEMO_ASM=<nome>`). As
//! peças são gravadas na pasta temporária da demonstração, com a forma que o comando precisa: rasgo e
//! lingueta, rolo, suporte sem simetria.

use crate::asm_cmd::{tipo_da_restricao, Pendente};
use crate::asm_ui::{AsmState, MateCmd};
use fenkra_core::{sketch::Curve, BoolOp, Document, Extent, Extrude, FeatureKind, Hole, HoleKind, Id, OriginPlane, PlaneRef, Sketch, SketchData};
use fenkra_montagem::proposta::{Classe, Elemento};
use fenkra_montagem::{Assembly, Geom, MateKind, MateRef, NodeKind, Placement, V3};

/// Perfil de uma extrusão: polígono fechado e círculos, no plano dado.
pub(crate) struct Perfil<'a> {
    pub plano: OriginPlane,
    pub pontos: &'a [[f64; 2]],
    pub circulos: &'a [([f64; 2], f64)],
    pub altura: f64,
}

/// Soma ao documento uma extrusão do perfil.
pub(crate) fn extrudar(d: &mut Document, p: &Perfil) {
    let mut s = SketchData::default();
    {
        let mut al = || d.alloc();
        let ids: Vec<Id> = p.pontos.iter().map(|q| s.add_point(&mut al, q[0], q[1])).collect();
        for i in 0..ids.len() {
            s.add_curve(&mut al, Curve::Line { a: ids[i], b: ids[(i + 1) % ids.len()] }, false);
        }
        for (c, r) in p.circulos {
            let c = s.add_point(&mut al, c[0], c[1]);
            s.add_curve(&mut al, Curve::Circle { c, r: *r }, false);
        }
    }
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(p.plano), data: s }));
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind(p.altura.to_string()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
}

pub(crate) fn peca(nome: &str, perfis: &[Perfil]) -> Document {
    let mut d = Document::new(nome);
    perfis.iter().for_each(|p| extrudar(&mut d, p));
    d
}

/// Retângulo de `a` a `b`, como polígono.
pub(crate) fn ret(a: [f64; 2], b: [f64; 2]) -> [[f64; 2]; 4] {
    [a, [b[0], a[1]], b, [a[0], b[1]]]
}

/// Bloco 80 × 50 × 20 com um rasgo de x = 25 a x = 55 (30 de largura), aberto em cima.
pub(crate) fn bloco_com_rasgo() -> Document {
    peca("Bloco com rasgo", &[Perfil { plano: OriginPlane::XY, pontos: &[[0., 0.], [80., 0.], [80., 50.], [55., 50.], [55., 15.], [25., 15.], [25., 50.], [0., 50.]], circulos: &[], altura: 20. }])
}

/// Suporte em L com um degrau: nenhum plano de simetria.
pub(crate) fn suporte() -> Document {
    peca(
        "Suporte",
        &[
            Perfil { plano: OriginPlane::XY, pontos: &[[0., 0.], [60., 0.], [60., 12.], [12., 12.], [12., 40.], [0., 40.]], circulos: &[], altura: 10. },
            Perfil { plano: OriginPlane::XY, pontos: &ret([0., 0.], [12., 12.]), circulos: &[], altura: 30. },
        ],
    )
}

/// Grava as peças na pasta da demonstração e monta com elas. O primeiro componente fica fixo.
pub(crate) fn montar(st: &mut AsmState, pecas: &[(&str, Document, V3)]) -> Vec<Id> {
    let Some(dir) = st.dir() else { return vec![] };
    let mut a = Assembly::new("Conjunto de exemplo");
    let ids = pecas
        .iter()
        .enumerate()
        .map(|(i, (arquivo, d, em))| {
            let _ = std::fs::write(dir.join(arquivo), d.to_json());
            let id = a.add_component(&d.name, NodeKind::Part { path: arquivo.to_string() }, Placement { origin: *em, ..Default::default() }, None);
            if let Some(n) = a.node_mut(id) {
                n.fixed = i == 0;
            }
            id
        })
        .collect();
    st.asm = a;
    st.dirty = true;
    st.refresh();
    ids
}

/// Face plana de uma peça, como o clique a deixaria.
pub(crate) fn face(comp: Id, p: V3, n: V3) -> Elemento {
    Elemento::novo(MateRef { comp, geom: Geom::Plane { p, n }, pick: Some(p), viva: None }, Classe::Face)
}

fn abrir_com(st: &mut AsmState, tipo: MateCmd, elementos: Vec<Elemento>) {
    let mut pen = Pendente::novo(tipo_da_restricao(tipo));
    for e in elementos {
        let k = pen.c.ativa;
        pen.textos[k].push(st.asm.name_of(e.r.comp));
        pen.c.receber(e);
    }
    st.cmd = Some(pen);
    crate::asm_cmd::atualizar(st);
    st.fantasma_novo = true;
}

pub fn demo(st: &mut AsmState, nome: &str) {
    match nome {
        // rolo Ø30 solto acima da placa: o fantasma encosta no topo
        "tangente" => {
            let placa = peca("Placa", &[Perfil { plano: OriginPlane::XY, pontos: &ret([0., 0.], [120., 60.]), circulos: &[], altura: 10. }]);
            let rolo = peca("Rolo", &[Perfil { plano: OriginPlane::YZ, pontos: &[], circulos: &[([0., 0.], 15.)], altura: 60. }]);
            let ids = montar(st, &[("placa_lisa.fkp", placa, [0.; 3]), ("rolo.fkp", rolo, [30., 30., 70.])]);
            let [placa, rolo] = ids[..] else { return };
            let mut cil = Elemento::novo(MateRef { comp: rolo, geom: Geom::Axis { p: [0.; 3], d: [1., 0., 0.] }, pick: Some([30., 0., 15.]), viva: None }, Classe::Face);
            cil.raio = Some(15.);
            abrir_com(st, MateCmd::Tangent, vec![face(placa, [60., 30., 10.], [0., 0., 1.]), cil]);
        }
        // lingueta de 20 fora do rasgo de 30: o fantasma vai para o centro dele
        "largura" => {
            let lingueta = peca("Lingueta", &[Perfil { plano: OriginPlane::XY, pontos: &ret([0., 0.], [20., 45.]), circulos: &[], altura: 20. }]);
            let ids = montar(st, &[("bloco_rasgo.fkp", bloco_com_rasgo(), [0.; 3]), ("lingueta.fkp", lingueta, [95., 15., 0.])]);
            let [bloco, ling] = ids[..] else { return };
            let faces = vec![face(bloco, [25., 32., 10.], [1., 0., 0.]), face(bloco, [55., 32., 10.], [-1., 0., 0.]), face(ling, [0., 22., 10.], [-1., 0., 0.]), face(ling, [20., 22., 10.], [1., 0., 0.])];
            abrir_com(st, MateCmd::Width, faces);
        }
        // espelhar: o suporte não tem simetria, então o comando propõe a peça oposta
        "espelho" | "espelho_pronto" => {
            let ids = montar(st, &[("suporte.fkp", suporte(), [30., 0., 0.])]);
            st.sel = ids.first().copied();
            crate::asm_espelho::abrir(st);
            crate::asm_espelho::demo_com_plano(st);
            if nome == "espelho_pronto" {
                if let Err(m) = crate::asm_espelho::aceitar(st) {
                    st.aviso = Some((m, true));
                }
            }
        }
        // parafuso num furo de quatro: fantasma nos outros três
        "reusar" | "reusar_pronto" => {
            let Some(par) = parafuso_no_furo(st) else { return };
            st.sel = Some(par);
            crate::asm_reuso::abrir(st);
            if nome == "reusar_pronto" {
                if let Err(m) = crate::asm_reuso::aceitar(st) {
                    st.aviso = Some((m, true));
                }
            }
        }
        // o parafuso foi afastado depois de preso: as restrições esperam o Atualizar
        "sob_pedido" => {
            let Some(par) = parafuso_no_furo(st) else { return };
            st.asm.sob_pedido = true;
            if let Some(n) = st.asm.node_mut(par) {
                n.placement.origin = [50., 30., 45.];
            }
            st.solve();
            st.refresh();
        }
        "rapida" => {
            montar(st, &[("placa_quatro.fkp", placa_de_quatro_furos(), [0.; 3]), ("parafuso_ex.fkp", parafuso(), [50., 30., 45.])]);
            let mut pen = Pendente::novo(fenkra_montagem::proposta::Tipo::Automatica);
            pen.rapida = true;
            st.cmd = Some(pen);
        }
        _ => {}
    }
}

/// Placa 100 × 60 × 10 com quatro furos Ø6,6 num comando só.
pub(crate) fn placa_de_quatro_furos() -> Document {
    let mut d = peca("Placa de quatro furos", &[Perfil { plano: OriginPlane::XY, pontos: &ret([0., 0.], [100., 60.]), circulos: &[], altura: 10. }]);
    let topo = d.add_offset_plane(PlaneRef::Origin(OriginPlane::XY), "10");
    let mut s = SketchData::default();
    {
        let mut al = || d.alloc();
        for q in [[20., 15.], [80., 15.], [20., 45.], [80., 45.]] {
            let p = s.add_point(&mut al, q[0], q[1]);
            s.add_curve(&mut al, Curve::Point { p }, false);
        }
    }
    let sketch = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Datum(topo), data: s }));
    d.add_feature(FeatureKind::Hole(Hole { sketch, kind: HoleKind::Simples, diameter: "6.6".into(), depth: Extent::ThroughAll, thread: None, thread_modeled: false, standard: None, points: vec![], dir: None, reverse: false, tip: None, taper: "0".into(), left_hand: false, extra: Default::default() }));
    d
}

/// Haste Ø6 × 16 de z = −16 a 0 e cabeça Ø10 × 4 por cima.
pub(crate) fn parafuso() -> Document {
    let mut d = peca("Parafuso", &[Perfil { plano: OriginPlane::XY, pontos: &[], circulos: &[([0., 0.], 5.)], altura: 4. }]);
    let baixo = d.add_offset_plane(PlaneRef::Origin(OriginPlane::XY), "-16");
    let mut s = SketchData::default();
    {
        let mut al = || d.alloc();
        let c = s.add_point(&mut al, 0., 0.);
        s.add_curve(&mut al, Curve::Circle { c, r: 3. }, false);
    }
    let sketch = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Datum(baixo), data: s }));
    d.add_feature(FeatureKind::Extrude(Extrude { sketch, op: BoolOp::Add, extent: Extent::Blind("16".into()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
    d
}

/// Placa com o parafuso já preso no primeiro furo: eixo com eixo e cabeça apoiada.
pub(crate) fn parafuso_no_furo(st: &mut AsmState) -> Option<Id> {
    let ids = montar(st, &[("placa_quatro.fkp", placa_de_quatro_furos(), [0.; 3]), ("parafuso_ex.fkp", parafuso(), [20., 15., 10.])]);
    let [placa, par] = ids[..] else { return None };
    let dir = st.dir()?;
    let mut lida = |comp: Id, arq: &str, q: V3| -> Option<MateRef> {
        let lp = st.cache.get(&dir.join(arq), true).ok()?;
        let geom = fenkra_montagem::load::geom_at(lp.shape.as_ref()?, q).ok()?;
        Some(MateRef { comp, geom, pick: Some(q), viva: fenkra_montagem::releitura::viva_da_face(lp, q) })
    };
    let furo = lida(placa, "placa_quatro.fkp", [23.3, 15., 5.])?;
    let haste = lida(par, "parafuso_ex.fkp", [3., 0., -8.])?;
    let topo = lida(placa, "placa_quatro.fkp", [50., 5., 10.])?;
    let apoio = lida(par, "parafuso_ex.fkp", [4., 0., 0.])?;
    st.asm.add_mate(MateKind::Coincident { flip: false }, furo, haste);
    st.asm.add_mate(MateKind::Contact, topo, apoio);
    st.solve();
    st.refresh();
    Some(par)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Face com face vira contato e eixo com eixo vira coincidência, sem escolher.
    #[test]
    fn restricao_rapida_escolhe_pelo_par() {
        use fenkra_montagem::proposta::tipo_rapido;
        let (p, e) = (Geom::Plane { p: [0.; 3], n: [0., 0., 1.] }, Geom::Axis { p: [0.; 3], d: [0., 0., 1.] });
        assert_eq!(tipo_rapido(&p, &p), MateKind::Contact);
        assert_eq!(tipo_rapido(&e, &e), MateKind::Coincident { flip: false });
    }

    /// O exemplo inteiro pela interface: um parafuso vira quatro, com um desfazer.
    #[test]
    fn reusar_padrao_pela_interface() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let dir = std::env::temp_dir().join("fenkra_teste_reuso_app");
        let _ = std::fs::create_dir_all(&dir);
        let mut st = AsmState::new(Assembly::new("t"), Some(dir.join("c.fka")));
        demo(&mut st, "reusar");
        assert_eq!(st.reuso.as_ref().unwrap().escolhidos(), vec![0, 1, 2]);
        let antes = st.undo.len();
        let r = crate::asm_reuso::aceitar(&mut st).unwrap();
        // eixo e apoio em cada um dos três
        assert_eq!((r.criados.len(), r.restricoes), (3, 6));
        assert!(r.nao_herdadas.is_empty() && st.report.converged);
        assert_eq!((st.asm.nodes.len(), st.undo.len()), (5, antes + 1));
    }

    /// As faces que a demonstração passa ao comando existem mesmo nas peças: medidas à mão no perfil.
    #[test]
    fn pecas_de_demonstracao_tem_o_volume_do_perfil() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let volume = |d: &Document| {
            let r = fenkra_solidos::recompute(d);
            assert!(r.status.values().all(|s| matches!(s, fenkra_solidos::Status::Ok)), "{:?}", r.status);
            r.bodies.iter().map(|b| b.mass.volume).sum::<f64>()
        };
        // 80 · 50 − 30 · 35 = 2950, por 20
        assert!((volume(&bloco_com_rasgo()) - 59_000.).abs() < 1e-2);
        // L: 60 · 12 + 12 · 28 = 1056, por 10; o degrau soma 12 · 12 · 20
        assert!((volume(&suporte()) - (10_560. + 2_880.)).abs() < 1e-2);
    }
}
