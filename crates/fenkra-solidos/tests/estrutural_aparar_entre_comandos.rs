// SPDX-License-Identifier: LGPL-2.1-or-later
//! Canto `Aparar` entre comandos de membro diferentes (teste da cobertura metálica, 13/12/2026).
//!
//! Defeito: no pórtico 2 × (5 × 3 m), com pilares num comando e vigas noutro, o pilar de 3000 mm saía
//! com 1000 mm; na cobertura lateral do Abel a viga U 150 crescia de 2500 para 2837 mm e duas peças
//! sumiam da lista de corte. Regra do canto: o comando anterior é o membro 1 (vai até a face de fora
//! do outro); o posterior para na face do anterior.

use fenkra_core::*;
use fenkra_solidos::{cut_list, recompute, CutRow, Status};

fn s(x: &str) -> String {
    x.to_string()
}

fn linha(d: &mut Document, a: [f64; 3], b: [f64; 3]) -> CurveRef {
    CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(a), b: PointRef::Fixed(b), start: "0".into(), end: "0".into() }))
}

fn membro(d: &mut Document, linhas: &[([f64; 3], [f64; 3])], des: &str, kind: SectionKind, dims: &[f64], canto: CornerMode) -> Id {
    let paths = linhas.iter().map(|(a, b)| linha(d, *a, *b)).collect();
    d.add_feature(FeatureKind::StructMember(StructMember {
        paths,
        family: s("Perfil"),
        designation: s(des),
        kind,
        dims: dims.iter().map(|v| v.to_string()).collect(),
        anchor: 0,
        angle: s("0"),
        off_x: s("0"),
        off_y: s("0"),
        ext1: s("0"),
        ext2: s("0"),
        corner: canto,
        gap: s("0"),
        joints: vec![],
        material: String::new(),
        mirror: false,
        tube_bend: None,
        fit: Default::default(),
    }))
}

/// Comprimentos da lista de corte de um comando, um por peça, em ordem crescente.
fn comprimentos(cl: &[CutRow], f: Id) -> Vec<f64> {
    let mut v: Vec<f64> = cl.iter().filter(|r| r.feature == f).flat_map(|r| std::iter::repeat_n(r.length, r.count)).collect();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v
}

fn sem_falha(d: &Document) {
    let r = recompute(d);
    for (id, st) in &r.status {
        assert!(matches!(st, Status::Ok), "comando {id:?}: {st:?}");
    }
}

const W200: [f64; 4] = [207., 133., 5.8, 8.4];
const W250: [f64; 4] = [251., 101., 4.8, 5.3];

/// Pórtico 2 × (5 × 3 m), pórticos a 4 m: 4 pilares W 200 num comando, 2 vigas W 250 noutro.
fn portico(vigas_antes: bool) -> (Document, Id, Id) {
    let mut d = Document::new("portico");
    let pil: Vec<_> = [0., 4000.].iter().flat_map(|&y| [0., 5000.].map(|x| ([x, y, 0.], [x, y, 3000.]))).collect();
    let vig: Vec<_> = [0., 4000.].iter().map(|&y| ([0., y, 3000.], [5000., y, 3000.])).collect();
    if vigas_antes {
        let v = membro(&mut d, &vig, "W 250", SectionKind::PerfilI, &W250, CornerMode::Aparar);
        let p = membro(&mut d, &pil, "W 200", SectionKind::PerfilI, &W200, CornerMode::Aparar);
        (d, p, v)
    } else {
        let p = membro(&mut d, &pil, "W 200", SectionKind::PerfilI, &W200, CornerMode::Aparar);
        let v = membro(&mut d, &vig, "W 250", SectionKind::PerfilI, &W250, CornerMode::Aparar);
        (d, p, v)
    }
}

fn perto(v: f64, alvo: f64) -> bool {
    (v - alvo).abs() <= 1.
}

#[test]
fn portico_pilares_primeiro_pilar_vai_ao_topo_da_viga_e_viga_para_na_face_do_pilar() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (d, p, v) = portico(false);
    sem_falha(&d);
    let cl = cut_list(&d);
    let lp = comprimentos(&cl, p);
    let lv = comprimentos(&cl, v);
    assert_eq!((lp.len(), lv.len()), (4, 2), "nenhuma peça some: {cl:?}");
    // pilar (membro 1): 3000 até o eixo da viga + meia altura da viga (125,5 mm) até a face de cima
    assert!(lp.iter().all(|l| perto(*l, 3000. + 251. / 2.)), "pilares {lp:?}");
    // viga (membro 2): 5000 menos o alcance do pilar de cada lado (meia aba ou meia altura do W 200)
    assert!(lv.iter().all(|l| perto(*l, 5000. - 133.) || perto(*l, 5000. - 207.)), "vigas {lv:?}");
}

#[test]
fn portico_vigas_primeiro_pilar_para_na_face_de_baixo_da_viga() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (d, p, v) = portico(true);
    sem_falha(&d);
    let cl = cut_list(&d);
    let lp = comprimentos(&cl, p);
    let lv = comprimentos(&cl, v);
    assert_eq!((lp.len(), lv.len()), (4, 2), "nenhuma peça some: {cl:?}");
    // pilar 3000 menos o aparo na face de baixo da viga (meia altura do W 250)
    assert!(lp.iter().all(|l| perto(*l, 3000. - 251. / 2.)), "pilares {lp:?}");
    assert!(lv.iter().all(|l| perto(*l, 5000. + 133.) || perto(*l, 5000. + 207.)), "vigas {lv:?}");
}

// Cobertura lateral do Abel: nós da listagem do pórtico espacial (m), origem no nó N34.
const NOS: [(&str, [f64; 3]); 24] = [
    ("N1", [18.577, 3.175, 6.440]),
    ("N2", [18.575, 1.885, 6.440]),
    ("N16", [18.577, 3.175, 7.140]),
    ("N19", [18.577, 1.885, 6.790]),
    ("N20", [18.577, 3.175, 6.790]),
    ("N21", [18.577, 1.885, 6.965]),
    ("N22", [18.577, 3.175, 6.965]),
    ("N23", [18.577, 1.885, 6.615]),
    ("N24", [18.577, 3.175, 6.615]),
    ("N27", [18.575, 1.885, 7.140]),
    ("N28", [21.075, 0.775, 6.440]),
    ("N29", [21.075, 1.885, 6.440]),
    ("N30", [21.075, 3.175, 6.440]),
    ("N31", [20.450, 0.775, 6.440]),
    ("N32", [19.825, 0.775, 6.440]),
    ("N33", [19.200, 0.775, 6.440]),
    ("N34", [18.575, 0.775, 6.440]),
    ("N36", [19.825, 3.175, 6.440]),
    ("N37", [20.450, 3.175, 6.440]),
    ("N38", [19.200, 3.175, 6.440]),
    ("N40", [18.577, 0.775, 7.140]),
    ("N41", [18.577, 0.775, 6.965]),
    ("N43", [18.577, 0.775, 6.790]),
    ("N46", [18.577, 0.775, 6.615]),
];

fn no(n: &str) -> [f64; 3] {
    let p = NOS.iter().find(|(k, _)| *k == n).unwrap().1;
    let o = NOS.iter().find(|(k, _)| *k == "N34").unwrap().1;
    [0, 1, 2].map(|i| ((p[i] - o[i]) * 1000.).round())
}

/// (perfil, cotas do U com a mesma altura, aba e espessura, peças)
type Grupo = (&'static str, [f64; 4], &'static [(&'static str, &'static str)]);
const ABEL: [Grupo; 4] = [
    ("Ue 80x50", [80., 50., 1.6, 1.6], &[("N28", "N30"), ("N1", "N30"), ("N34", "N1")]),
    ("Ue 80x40", [80., 40., 1.6, 1.6], &[("N34", "N28"), ("N32", "N36"), ("N31", "N37"), ("N33", "N38")]),
    (
        "Ue 50x25",
        [50., 25., 2., 2.],
        &[("N19", "N20"), ("N21", "N22"), ("N23", "N24"), ("N2", "N27"), ("N41", "N21"), ("N43", "N19"), ("N46", "N23"), ("N34", "N40"), ("N1", "N16"), ("N40", "N16")],
    ),
    ("Ue 150x75", [150., 75., 3., 3.], &[("N2", "N29")]),
];

fn abel(grupos: &[Grupo]) -> (Document, Vec<Id>) {
    let mut d = Document::new("abel");
    let mut ids = vec![];
    for (des, dims, pecas) in grupos {
        let ls: Vec<_> = pecas.iter().map(|(a, b)| (no(a), no(b))).collect();
        ids.push(membro(&mut d, &ls, des, SectionKind::PerfilU, dims, CornerMode::Aparar));
    }
    (d, ids)
}

/// Caso reduzido do Abel: a viga U 150 (comando posterior) entre o montante U 50 (ponta comum em N2)
/// e a longarina U 80 (em T no meio dela, em N29). Ela para nas duas faces: nunca cresce.
#[test]
fn abel_reduzido_viga_u150_para_nas_faces_e_nao_cresce() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let grupos: [Grupo; 3] = [("Ue 80x50", ABEL[0].1, &[("N28", "N30")]), ("Ue 50x25", ABEL[2].1, &[("N2", "N27")]), ABEL[3]];
    let (d, ids) = abel(&grupos);
    sem_falha(&d);
    let cl = cut_list(&d);
    assert_eq!(cl.iter().map(|r| r.count).sum::<usize>(), 3, "{cl:?}");
    let l = comprimentos(&cl, ids[2]);
    assert_eq!(l.len(), 1);
    // 2500 menos o alcance da U 80x50 (meia aba 25 ou meia altura 40) e o da U 50x25 (12,5 ou 25)
    let ok = [25., 40.].iter().any(|a| [12.5, 25.].iter().any(|b| perto(l[0], 2500. - a - b)));
    assert!(ok, "U 150: {}", l[0]);
    // os anteriores não mudam: cada um só tem um vizinho posterior (a U 150), que não passa da ponta
    assert!(perto(comprimentos(&cl, ids[0])[0], 2400.), "{cl:?}");
}

/// Cobertura inteira: 18 peças na lista e cada uma perto do comprimento eixo a eixo (no máximo o
/// alcance de duas seções vizinhas a mais ou a menos).
#[test]
fn abel_inteiro_nenhuma_peca_some_nem_cresce() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (d, ids) = abel(&ABEL);
    sem_falha(&d);
    let cl = cut_list(&d);
    assert_eq!(cl.iter().map(|r| r.count).sum::<usize>(), 18, "{cl:?}");
    for ((_, _, pecas), id) in ABEL.iter().zip(&ids) {
        let mut eixo: Vec<f64> = pecas
            .iter()
            .map(|(a, b)| {
                let (p, q) = (no(a), no(b));
                ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
            })
            .collect();
        eixo.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let l = comprimentos(&cl, *id);
        assert_eq!(l.len(), eixo.len(), "{cl:?}");
        // a maior meia-cota de seção vizinha é 75 (U 150): duas pontas, 150 mm no máximo
        for (c, e) in l.iter().zip(&eixo) {
            assert!((c - e).abs() <= 150. + 1., "peça de eixo {e} saiu com {c}: {cl:?}");
        }
    }
    // a U 150 nunca cresce além do eixo
    assert!(comprimentos(&cl, ids[3])[0] <= 2500. + 1., "{cl:?}");
}

/// Cobertura do Abel com os perfis Ue de verdade (NBR 6355, raio interno = t), eixo a eixo: a massa
/// fica a 2 % dos 78,91 kg da tabela do programa de cálculo. Com `Aparar`, as 18 peças continuam
/// na lista e a massa só cai (as pontas param nas faces).
#[test]
fn abel_com_ue_massa_perto_da_tabela_de_calculo() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let ue: [[f64; 4]; 4] = [[80., 50., 20., 1.6], [80., 40., 15., 1.6], [50., 25., 10., 2.], [150., 75., 15., 3.]];
    let massa = |canto: CornerMode| {
        let mut d = Document::new("abel_ue");
        for ((des, _, pecas), dims) in ABEL.iter().zip(&ue) {
            let ls: Vec<_> = pecas.iter().map(|(a, b)| (no(a), no(b))).collect();
            membro(&mut d, &ls, des, SectionKind::PerfilUe, dims, canto);
        }
        // sem canto, o aviso de ponta no meio de outro membro é esperado; erro, nunca
        if canto == CornerMode::Aparar {
            sem_falha(&d);
        }
        assert!(recompute(&d).status.values().all(|s| !matches!(s, Status::Error(_))));
        let cl = cut_list(&d);
        assert_eq!(cl.iter().map(|r| r.count).sum::<usize>(), 18, "{canto:?}: {cl:?}");
        let v: f64 = recompute(&d).bodies.iter().map(|b| b.mass.volume).sum();
        v * 7.85e-6
    };
    let eixo = massa(CornerMode::Nenhum);
    assert!((eixo - 78.91).abs() / 78.91 <= 0.02, "massa eixo a eixo {eixo:.2} kg");
    let aparado = massa(CornerMode::Aparar);
    assert!(aparado < eixo && aparado > 0.9 * eixo, "massa aparada {aparado:.2} kg contra {eixo:.2}");
}
