// SPDX-License-Identifier: LGPL-2.1-or-later
//! Faces criadas por padrão e espelho: nome próprio (servem de referência na montagem) e a cor do
//! comando copiado.

mod common;

use common::*;
use fenkra_core::*;
use fenkra_solidos::copias::aparencias;
use fenkra_solidos::{recompute, refs, BodyResult, Status};
use std::f64::consts::PI;

const XY: PlaneRef = PlaneRef::Origin(OriginPlane::XY);
const VERMELHO: Appearance = Appearance { color: [200, 30, 30], finish: Finish::Fosco, texture: None };
const AZUL: Appearance = Appearance { color: [20, 40, 210], finish: Finish::Fosco, texture: None };

fn espelho(sources: Vec<Id>) -> FeatureKind {
    FeatureKind::Mirror(Mirror { plane: PlaneRef::Origin(OriginPlane::YZ), sources })
}

fn linear(sources: Vec<Id>, count: &str, passo: &str, skip: Vec<(u32, u32)>) -> FeatureKind {
    let kind = PatternKind::Linear { dir: AxisRef::Origin(OriginAxis::X), count: count.into(), spacing: passo.into(), dir2: None, count2: "1".into(), spacing2: "0".into(), total: false };
    FeatureKind::Pattern(Pattern { kind, sources, skip })
}

fn faces_de(b: &BodyResult, dono: Id) -> Vec<usize> {
    (0..b.face_owner.len()).filter(|i| b.face_owner[*i] == dono).collect()
}

/// Toda face do dono tem chave, e a chave leva de volta a ela sem ajuda do ponto clicado.
fn chaves_unicas(b: &BodyResult, dono: Id) {
    let topo = fenkra_kernel::Topology { faces: b.mesh.face_info.clone(), ..Default::default() };
    let v = refs::View { topo: &topo, owners: &b.face_owner, roles: &b.face_role };
    for i in faces_de(b, dono) {
        let k = b.face_key(i).unwrap_or_else(|| panic!("face {i} sem nome"));
        assert_eq!(refs::find_face(&v, &k, None), Ok(i));
    }
}

/// Bloco de 10 × 20 × 10 em x de 5 a 15, espelhado em YZ: dois blocos, 4000 mm³, x de -15 a 15.
#[test]
fn faces_do_espelho_tem_nome_e_cor_do_original() {
    if !kernel_disponivel() {
        return;
    }
    for corpo_inteiro in [false, true] {
        let mut d = Document::new("espelho");
        let sk = sk_rect(&mut d, XY, [5., 0.], [15., 20.]);
        let e = d.add_feature(ext(sk, BoolOp::Add, "10"));
        d.feature_mut(e).unwrap().appearance = Some(VERMELHO);
        let m = d.add_feature(espelho(if corpo_inteiro { vec![] } else { vec![e] }));
        let r = recompute(&d);
        assert_eq!(r.status[&m], Status::Ok);
        assert!((volume_total(&r) - 4000.).abs() < 1e-6);
        let (lo, hi) = caixa_envolvente(&d);
        assert!((lo[0] + 15.).abs() < 1e-3 && (hi[0] - 15.).abs() < 1e-3);
        let b = &r.bodies[0];
        assert_eq!(faces_de(b, m).len(), 6);
        chaves_unicas(b, m);
        // a face de fora do espelho (x = -15) é a cópia de uma lateral
        let fora = faces_de(b, m).into_iter().find(|i| b.mesh.face_info[*i].dir[0] < -0.99).unwrap();
        let nome = refs::nome_face(&d, &b.face_key(fora).unwrap(), &|s| s.to_string());
        assert!(nome.contains(if corpo_inteiro { "cópia 1, face copiada" } else { "cópia 1, lateral" }), "{nome}");
        // a cor vem do comando copiado, e a do espelho vence quando ele tem uma
        let cores = aparencias(&d, &b.face_owner, &b.face_role);
        assert!(faces_de(b, m).iter().all(|i| cores[*i] == Some(VERMELHO)));
        assert!(faces_de(b, e).iter().all(|i| cores[*i].is_none()), "o original já tem a própria");
        d.feature_mut(m).unwrap().appearance = Some(AZUL);
        assert!(aparencias(&d, &b.face_owner, &b.face_role).iter().all(|c| c.is_none()));
    }
}

/// Placa 100 × 20 × 5 com um pino (raio 3, altura 10 a partir de z = 0) e um furo (raio 2), repetidos
/// três vezes a cada 30 mm. Volume = 10000 + 3·π·9·5 − 3·π·4·5.
#[test]
fn padrao_de_dois_comandos_leva_a_cor_de_cada_um() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("padrão");
    let base = sk_rect(&mut d, XY, [0., 0.], [100., 20.]);
    d.add_feature(ext(base, BoolOp::Add, "5"));
    let sp = sk_circulos(&mut d, XY, &[([10., 10.], 3.)]);
    let pino = d.add_feature(ext(sp, BoolOp::Add, "10"));
    let sf = sk_circulos(&mut d, XY, &[([20., 10.], 2.)]);
    let mut corte = ext(sf, BoolOp::Cut, "5");
    if let FeatureKind::Extrude(e) = &mut corte {
        e.reverse = true;
    }
    let furo = d.add_feature(corte);
    d.feature_mut(pino).unwrap().appearance = Some(VERMELHO);
    d.feature_mut(furo).unwrap().appearance = Some(AZUL);
    let p = d.add_feature(linear(vec![pino, furo], "3", "30", vec![]));
    let r = recompute(&d);
    assert_eq!(r.status[&p], Status::Ok, "{:?}", r.status);
    let esperado = 10000. + 3. * PI * 9. * 5. - 3. * PI * 4. * 5.;
    assert!((volume_total(&r) - esperado).abs() < 1e-3, "{} != {esperado}", volume_total(&r));
    let b = &r.bodies[0];
    chaves_unicas(b, p);
    let cores = aparencias(&d, &b.face_owner, &b.face_role);
    let cilindros = |cor: Appearance| faces_de(b, p).into_iter().filter(|i| b.mesh.face_info[*i].kind == 1 && cores[*i] == Some(cor)).count();
    assert_eq!((cilindros(VERMELHO), cilindros(AZUL)), (2, 2));
    // o arquivo gravado volta igual
    let volta = Document::from_json(&d.to_json()).unwrap();
    let rv = recompute(&volta);
    assert_eq!(rv.bodies[0].face_role, b.face_role);
}

/// Pular a cópia do meio não troca o nome da última.
#[test]
fn pular_uma_instancia_nao_troca_o_nome_das_outras() {
    if !kernel_disponivel() {
        return;
    }
    let peca = |skip: Vec<(u32, u32)>| {
        let mut d = Document::new("pular");
        let sk = sk_rect(&mut d, XY, [0., 0.], [10., 10.]);
        let e = d.add_feature(ext(sk, BoolOp::Add, "10"));
        let p = d.add_feature(linear(vec![e], "3", "20", skip));
        (recompute(&d), p)
    };
    // a face de fora da última cópia, em x = 50
    let ultima = |r: &fenkra_solidos::RecomputeResult, p: Id| {
        let b = &r.bodies[0];
        let i = faces_de(b, p).into_iter().find(|i| b.mesh.face_info[*i].dir[0] > 0.99 && (b.mesh.face_info[*i].point[0] - 50.).abs() < 1e-6).unwrap();
        b.face_role[i]
    };
    let (a, pa) = peca(vec![]);
    let (b, pb) = peca(vec![(1, 0)]);
    assert!((volume_total(&a) - 3000.).abs() < 1e-6 && (volume_total(&b) - 2000.).abs() < 1e-6);
    assert_eq!(ultima(&a, pa), ultima(&b, pb));
}
