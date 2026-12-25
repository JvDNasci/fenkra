// SPDX-License-Identifier: LGPL-2.1-or-later
//! B490: o membro com várias linhas é o coletor. Troca de perfil no grupo, soltar, incorporar,
//! multiedição e arquivo antigo, sempre conferindo status, volume, caixa e lista de corte.

use fenkra_core::*;
use fenkra_solidos::st_coletor::{self, Recusa};
use fenkra_solidos::structural::{self, Family};
use fenkra_solidos::{cut_list, recompute, structural_members, Status};

fn s(x: &str) -> String {
    x.into()
}

fn linha(d: &mut Document, a: [f64; 3], b: [f64; 3]) -> CurveRef {
    CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(a), b: PointRef::Fixed(b), start: s("0"), end: s("0") }))
}

fn membro(paths: Vec<CurveRef>, corner: CornerMode) -> StructMember {
    StructMember {
        paths,
        family: s("Tubo quadrado"),
        designation: s("40x3"),
        kind: SectionKind::TuboQuadrado,
        dims: vec![s("40"), s("3")],
        anchor: 0,
        angle: s("0"),
        off_x: s("0"),
        off_y: s("0"),
        ext1: s("0"),
        ext2: s("0"),
        corner,
        gap: s("0"),
        joints: vec![],
        material: String::new(),
        mirror: false,
        tube_bend: None,
        fit: Default::default(),
    }
}

/// Quatro montantes de 500 mm separados (sem cantos).
fn montantes() -> (Document, Id) {
    let mut d = Document::new("c");
    let paths = (0..4).map(|i| linha(&mut d, [i as f64 * 300., 0., 0.], [i as f64 * 300., 0., 500.])).collect();
    let f = d.add_feature(FeatureKind::StructMember(membro(paths, CornerMode::MeiaEsquadria)));
    (d, f)
}

/// (volume, caixa no mundo) de cada trecho do comando, na ordem.
fn trechos(d: &Document, f: Id) -> Vec<(f64, [f64; 6])> {
    let mut v: Vec<_> = structural_members(d).into_iter().filter(|m| m.feature == f).collect();
    v.sort_by_key(|m| m.index);
    v.iter()
        .map(|m| {
            let (lo, hi) = m.shape.bbox().unwrap();
            let y = m.frame.y();
            let mut caixa = [f64::MAX, f64::MAX, f64::MAX, f64::MIN, f64::MIN, f64::MIN];
            for c in 0..8 {
                let p = [if c & 1 == 0 { lo[0] } else { hi[0] }, if c & 2 == 0 { lo[1] } else { hi[1] }, if c & 4 == 0 { lo[2] } else { hi[2] }];
                for k in 0..3 {
                    let w = m.frame.origin[k] + m.frame.x[k] * p[0] + y[k] * p[1] + m.frame.normal[k] * p[2];
                    caixa[k] = caixa[k].min(w);
                    caixa[k + 3] = caixa[k + 3].max(w);
                }
            }
            (m.shape.mass().volume, caixa)
        })
        .collect()
}

fn sem_erro(d: &Document) {
    let r = recompute(d);
    assert!(r.status.values().all(|x| !matches!(x, Status::Error(_))), "{:?}", r.status);
}

fn total(d: &Document) -> f64 {
    recompute(d).bodies.iter().map(|b| b.mass.volume).sum()
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-4 * b.abs().max(1.)
}

fn mesmos(a: &(f64, [f64; 6]), b: &(f64, [f64; 6])) -> bool {
    perto(a.0, b.0) && a.1.iter().zip(&b.1).all(|(x, y)| (x - y).abs() < 1e-3)
}

fn m_de(d: &Document, f: Id) -> &StructMember {
    match d.feature(f).map(|x| &x.kind) {
        Some(FeatureKind::StructMember(m)) => m,
        _ => panic!("não é membro"),
    }
}

fn trocar(d: &mut Document, f: Id, fam: &Family, i: usize) {
    assert_eq!(st_coletor::aplicar_perfil_em(d, &[f], fam, i), 1);
}

#[test]
fn trocar_familia_no_coletor_muda_os_quatro_e_a_lista() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (mut d, f) = montantes();
    let fams = structural::builtin();
    for kind in [SectionKind::TuboRedondo, SectionKind::TuboQuadrado, SectionKind::TuboRetangular, SectionKind::PerfilI, SectionKind::PerfilU] {
        let fam = fams.iter().find(|x| x.kind == kind).unwrap();
        let i = fam.sizes.len() - 1;
        trocar(&mut d, f, fam, i);
        let m = m_de(&d, f);
        assert_eq!((m.dims.len(), m.designation.as_str(), m.kind), (structural::dim_names(kind).len(), fam.sizes[i].0.as_str(), kind));
        assert!(m.dims.iter().zip(&fam.sizes[i].1).all(|(a, b)| a.parse::<f64>().unwrap() == *b), "cota herdada: {:?}", m.dims);
        sem_erro(&d);
        let (laços, w, h, _) = structural::section(kind, &fam.sizes[i].1).unwrap();
        let _ = laços;
        let t = trechos(&d, f);
        assert_eq!(t.len(), 4, "{kind:?}");
        for (k, (v, caixa)) in t.iter().enumerate() {
            assert!(perto(*v, t[0].0) && *v > 0., "{kind:?}: {v}");
            assert!((caixa[5] - caixa[2] - 500.).abs() < 1e-2, "{kind:?}: {caixa:?}");
            let lados = [caixa[3] - caixa[0], caixa[4] - caixa[1]];
            assert!((lados[0].max(lados[1]) - w.max(h)).abs() < 0.05 && (lados[0].min(lados[1]) - w.min(h)).abs() < 0.05, "{kind:?} {k}: {lados:?} != {w}x{h}");
        }
        let cl = cut_list(&d);
        assert_eq!(cl.iter().map(|r| r.count).sum::<usize>(), 4);
        assert!(cl.iter().all(|r| r.designation.contains(&fam.sizes[i].0)), "{:?}", cl.iter().map(|r| &r.designation).collect::<Vec<_>>());
    }
}

#[test]
fn trocar_para_perfil_aberto_tira_o_tubo_dobrado() {
    let (mut d, f) = montantes();
    if let Some(FeatureKind::StructMember(m)) = d.feature_mut(f).map(|x| &mut x.kind) {
        m.tube_bend = Some(TubeBend::default());
    }
    let fams = structural::builtin();
    trocar(&mut d, f, fams.iter().find(|x| x.kind == SectionKind::PerfilU).unwrap(), 0);
    assert!(m_de(&d, f).tube_bend.is_none());
}

#[test]
fn soltar_mudar_o_grupo_e_incorporar() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (mut d, f) = montantes();
    let antes = trechos(&d, f);
    let v0 = total(&d);
    let solto = st_coletor::soltar(&mut d, f, 1).unwrap();
    sem_erro(&d);
    assert!(perto(total(&d), v0));
    assert_eq!((m_de(&d, f).paths.len(), m_de(&d, solto).paths.len()), (3, 1));
    assert!(mesmos(&trechos(&d, solto)[0], &antes[1]));
    assert_eq!(d.feature_index(solto), d.feature_index(f).map(|i| i + 1));
    assert_eq!(st_coletor::soltar(&mut d, solto, 0), Err(Recusa::LinhaUnica));
    // mudar o grupo não mexe no solto
    let fams = structural::builtin();
    let fam = fams.iter().find(|x| x.kind == SectionKind::TuboRedondo).unwrap();
    trocar(&mut d, f, fam, 0);
    assert_eq!(m_de(&d, solto).designation, "40x3");
    assert!(mesmos(&trechos(&d, solto)[0], &antes[1]));
    assert!(trechos(&d, f).iter().all(|t| !perto(t.0, antes[0].0)));
    // incorporar: herda a configuração do grupo
    st_coletor::incorporar(&mut d, solto, f).unwrap();
    sem_erro(&d);
    assert!(d.feature(solto).is_none());
    let t = trechos(&d, f);
    assert_eq!(t.len(), 4);
    assert!(t.iter().all(|x| perto(x.0, t[0].0)));
    assert_eq!(cut_list(&d).iter().map(|r| r.count).sum::<usize>(), 4);
}

/// Soltar não muda o corte de nenhum canto, mesmo quando quem continua depende da ordem.
#[test]
fn soltar_preserva_os_cantos() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    for modo in [CornerMode::Aparar, CornerMode::MeiaEsquadria, CornerMode::Encaixe, CornerMode::Nenhum] {
        for item in 0..4 {
            let mut d = Document::new("q");
            let p = [[0., 0., 0.], [600., 0., 0.], [600., 400., 0.], [0., 400., 0.]];
            let paths = (0..4).map(|i| linha(&mut d, p[i], p[(i + 1) % 4])).collect();
            let f = d.add_feature(FeatureKind::StructMember(membro(paths, modo)));
            let antes = trechos(&d, f);
            let v0 = total(&d);
            let solto = st_coletor::soltar(&mut d, f, item).unwrap();
            sem_erro(&d);
            assert!(perto(total(&d), v0), "{modo:?} {item}: {} != {v0}", total(&d));
            assert!(mesmos(&trechos(&d, solto)[0], &antes[item]), "{modo:?} {item}: o solto mudou");
            let resto = trechos(&d, f);
            for (k, i) in (0..4).filter(|i| *i != item).enumerate() {
                assert!(mesmos(&resto[k], &antes[i]), "{modo:?} soltando {item}: trecho {i} mudou {:?} -> {:?}", antes[i], resto[k]);
            }
        }
    }
}

#[test]
fn soltar_leva_ancoras_chaves_de_face_e_juncoes() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (mut d, f) = montantes();
    // âncora de ponta no trecho 2 e chave de face no topo do trecho 1
    let topo = [318.5, 0., 500.];
    let chave = FaceKey { owner: f, role: -1, kind: 0, normal_or_axis: [0., 0., 1.], area: 40. * 40. - 34. * 34. };
    let fica = FaceKey { owner: f, ..chave };
    let esp = d.add_feature(FeatureKind::Thickness(Thickness { faces: vec![topo, [618.5, 0., 500.]], value: s("1"), face_keys: vec![Some(chave), Some(fica)], remove: false, regras: vec![] }));
    d.feature_mut(esp).unwrap().suppressed = true;
    d.feature_mut(esp).unwrap().ancoras = vec![Ancora { campo: s("at"), ponto: [600., 0., 500.], chave: ChaveAncora::PontaMembro { membro: f, trecho: 2, fim: true } }];
    let solto = st_coletor::soltar(&mut d, f, 1).unwrap();
    let g = d.feature(esp).unwrap();
    let FeatureKind::Thickness(t) = &g.kind else { unreachable!() };
    assert_eq!(t.face_keys[0].unwrap().owner, solto, "a face do solto segue com ele");
    assert_eq!(t.face_keys[1].unwrap().owner, f);
    assert_eq!(g.ancoras[0].chave, ChaveAncora::PontaMembro { membro: f, trecho: 1, fim: true });
    st_coletor::incorporar(&mut d, solto, f).unwrap();
    let FeatureKind::Thickness(t) = &d.feature(esp).unwrap().kind else { unreachable!() };
    assert_eq!(t.face_keys[0].unwrap().owner, f);
}

#[test]
fn multiedicao_entre_membros_e_coletores() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (mut d, f) = montantes();
    let solto = st_coletor::soltar(&mut d, f, 0).unwrap();
    let fams = structural::builtin();
    let fam = fams.iter().find(|x| x.kind == SectionKind::TuboRetangular).unwrap();
    assert_eq!(st_coletor::aplicar_perfil_em(&mut d, &[f, solto], fam, 0), 2);
    sem_erro(&d);
    let todos: Vec<_> = trechos(&d, f).into_iter().chain(trechos(&d, solto)).collect();
    assert_eq!(todos.len(), 4);
    assert!(todos.iter().all(|t| perto(t.0, todos[0].0)));
    assert_eq!(cut_list(&d).iter().map(|r| r.count).sum::<usize>(), 4);
}

/// Arquivo com os membros já separados (como antes do B490) abre igual.
#[test]
fn arquivo_antigo_abre_igual() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (mut d, f) = montantes();
    let ids = d.split_struct_member(f);
    assert_eq!(ids.len(), 4);
    let volta: Document = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
    assert!(volta == d);
    sem_erro(&volta);
    assert!(perto(total(&volta), total(&d)));
    for id in ids {
        assert!(mesmos(&trechos(&volta, id)[0], &trechos(&d, id)[0]));
        assert_eq!(st_coletor::itens_das_linhas(&volta, id).len(), 1);
    }
}
