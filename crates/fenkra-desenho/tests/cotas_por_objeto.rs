// SPDX-License-Identifier: LGPL-2.1-or-later
//! B614: cota entre pontos escolhidos por objeto (eixo de pilar, chumbador, furo, canto, ponto de
//! esboço), que acompanha o modelo e avisa quando o ponto some. Valores calculados à mão.

use fenkra_core::ligacao::{Ligacao, PontaRef, TipoLigacao};
use fenkra_core::sketch::Curve;
use fenkra_core::*;
use fenkra_desenho::detalhar::{conferir, detalhar, CotaEntre, Detalhado, Pedido, Vista};
use fenkra_desenho::layout::{dim_value, sheet};
use fenkra_desenho::source::Models;
use fenkra_desenho::{DimKind, Source};

fn s(x: &str) -> String {
    x.to_string()
}

fn pilar(d: &mut Document, nome: &str, x: f64, altura: f64, kind: SectionKind, dims: &[&str]) -> Id {
    let caminho = CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed([x, 0., 0.]), b: PointRef::Fixed([x, 0., altura]), start: s("0"), end: s("0") }));
    let id = d.add_feature(FeatureKind::StructMember(StructMember {
        paths: vec![caminho],
        family: s("Perfil"),
        designation: s("p"),
        kind,
        dims: dims.iter().map(|x| s(x)).collect(),
        anchor: 0,
        angle: s("0"),
        off_x: s("0"),
        off_y: s("0"),
        ext1: s("0"),
        ext2: s("0"),
        corner: CornerMode::Nenhum,
        gap: s("0"),
        joints: vec![],
        material: String::new(),
        mirror: false,
        tube_bend: None,
        fit: Default::default(),
    }));
    d.feature_mut(id).unwrap().name = s(nome);
    id
}

/// Dois pilares de perfil I 200 × 100 a `vao` um do outro, cada um com placa de base. Com M20 a placa
/// sai 240 × 340 e os chumbadores a 40 da borda: 160 entre colunas e 260 entre linhas.
fn bases(vao: f64) -> Document {
    let mut d = Document::new("bases");
    for (nome, base, x) in [("Pilar A", "Base A", 0.), ("Pilar B", "Base B", vao)] {
        let p = pilar(&mut d, nome, x, 1000., SectionKind::PerfilI, &["200", "100", "4.3", "5.2"]);
        let l = fenkra_solidos::ligacoes::criar(&mut d, Ligacao::nova(TipoLigacao::PlacaDeBase, PontaRef { membro: p, trecho: 0, fim: false }, None)).unwrap();
        d.feature_mut(l).unwrap().name = s(base);
    }
    d
}

fn cota(de: &str, para: &str, tipo: DimKind) -> CotaEntre {
    CotaEntre { de: s(de), para: s(para), tipo, vista: None }
}

fn pasta(nome: &str, doc: &Document) -> (std::path::PathBuf, Source) {
    let p = std::env::temp_dir().join(format!("fenkra_cota_{nome}_{}", std::process::id()));
    std::fs::create_dir_all(&p).unwrap();
    std::fs::write(p.join("p.fkp"), doc.to_json()).unwrap();
    (p, Source { path: s("p.fkp"), display_state: String::new(), hidden: vec![] })
}

fn gerar(nome: &str, doc: &Document, vistas: &[Vista], entre: Vec<CotaEntre>) -> Result<(Detalhado, Models, std::path::PathBuf), String> {
    let (dir, fonte) = pasta(nome, doc);
    let mut m = Models::new(Some(dir.clone()));
    let p = Pedido { vistas: vistas.to_vec(), entre, ..Default::default() };
    detalhar(&fonte, &mut m, &p).map(|d| (d, m, dir))
}

/// Valor de cada cota por objeto, na ordem pedida, medido no modelo como está agora.
fn valores(det: &Detalhado, m: &mut Models) -> Vec<f64> {
    det.desenho
        .dims
        .iter()
        .filter(|c| !c.alvos.is_empty())
        .map(|c| {
            let v = det.desenho.view(c.view).unwrap();
            let p = m.proj(&det.desenho, c.view);
            let atual = fenkra_desenho::pontos::viva(c, &v.source, m).0;
            dim_value(&atual, v, &p).unwrap().0
        })
        .collect()
}

#[track_caller]
fn perto(achado: &[f64], esperado: &[f64]) {
    assert!(achado.len() == esperado.len() && achado.iter().zip(esperado).all(|(a, b)| (a - b).abs() < 0.05), "{achado:?} contra {esperado:?}");
}

#[test]
fn planta_de_bases_eixo_a_eixo_e_chumbadores() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let entre = vec![
        cota("eixo:Pilar A", "eixo:Pilar B", DimKind::Horizontal),
        // #1→#2 é o passo entre linhas; #1→#3, entre colunas
        cota("chumbador:Base A#1", "chumbador:Base A#2", DimKind::Aligned),
        cota("chumbador:Base A#1", "chumbador:Base A#3", DimKind::Aligned),
        cota("chumbador:Base A#1", "chumbador:Base B#1", DimKind::Horizontal),
    ];
    let (det, mut m, dir) = gerar("bases", &bases(3000.), &[Vista::Frente, Vista::Superior], entre).unwrap();
    perto(&valores(&det, &mut m), &[3000., 260., 160., 3000.]);
    let c = conferir(&det.desenho, &mut m);
    assert!(c.cotas_perdidas.is_empty(), "{:?}", c.cotas_perdidas);

    // o desenho salvo acompanha a peça: o pilar B vai para 3500
    std::fs::write(dir.join("p.fkp"), bases(3500.).to_json()).unwrap();
    let mut m = Models::new(Some(dir.clone()));
    perto(&valores(&det, &mut m), &[3500., 260., 160., 3500.]);

    // sem o pilar B (e a base dele), as cotas que o usavam avisam o que sumiu
    let mut sem = bases(3000.);
    sem.features.retain(|f| f.name != "Pilar B" && f.name != "Base B");
    std::fs::write(dir.join("p.fkp"), sem.to_json()).unwrap();
    let mut m = Models::new(Some(dir));
    let c = conferir(&det.desenho, &mut m);
    assert_eq!(c.cotas_perdidas.len(), 2, "{:?}", c.cotas_perdidas);
    assert!(c.cotas_perdidas.iter().all(|x| x.contains("sumiu")), "{:?}", c.cotas_perdidas);
    assert!(!sheet(&det.desenho, det.desenho.sheets[0].id, &mut m).is_empty());
}

#[test]
fn altura_do_pilar_entre_inicio_e_fim() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("pilar");
    pilar(&mut d, "Pilar", 0., 1000., SectionKind::TuboQuadrado, &["40", "3"]);
    let mut c = cota("inicio:Pilar", "fim:Pilar", DimKind::Vertical);
    c.vista = Some(Vista::Frente);
    let (det, mut m, _) = gerar("altura", &d, &[Vista::Frente], vec![c]).unwrap();
    perto(&valores(&det, &mut m), &[1000.]);
}

/// Placa 80 × 80 (tubo 40 + 20 de sobra) com furos a 15 da borda: 50 entre furos, 80 entre cantos.
#[test]
fn furos_e_cantos_da_placa_de_extremidade() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("topo");
    pilar(&mut d, "Pilar", 0., 80., SectionKind::TuboQuadrado, &["40", "3"]);
    let mut pl = StructPlate::nova([0., 0., 80.], "8", "20");
    pl.holes = Some(PlateHoles { diameter: s("10"), edge: s("15") });
    let id = d.add_feature(FeatureKind::StructPlate(pl));
    d.feature_mut(id).unwrap().name = s("Topo");
    let entre = vec![cota("furo:Topo#1", "furo:Topo#2", DimKind::Aligned), cota("canto:Topo#1", "canto:Topo#2", DimKind::Aligned)];
    let (det, mut m, _) = gerar("placa", &d, &[Vista::Superior], entre).unwrap();
    perto(&valores(&det, &mut m), &[50., 80.]);
}

#[test]
fn ponto_de_esboco_e_identificador_errado() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("chapa");
    let mut data = SketchData::default();
    let mut n = 16_000_000u64;
    let mut al = move || {
        n += 1;
        Id(n)
    };
    let ids: Vec<Id> = [[0., 0.], [120., 0.], [120., 50.], [0., 50.]].iter().map(|p: &[f64; 2]| data.add_point(&mut al, p[0], p[1])).collect();
    for i in 0..4 {
        data.add_curve(&mut al, Curve::Line { a: ids[i], b: ids[(i + 1) % 4] }, false);
    }
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
    d.feature_mut(sk).unwrap().name = s("Contorno");
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind(s("10")), reverse: false, taper: s("0"), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
    let de = format!("ponto:Contorno#{}", ids[0].0);
    let para = format!("ponto:Contorno#{}", ids[1].0);
    let (det, mut m, _) = gerar("esboco", &d, &[Vista::Superior], vec![cota(&de, &para, DimKind::Horizontal)]).unwrap();
    perto(&valores(&det, &mut m), &[120.]);

    for (errado, esperado) in [("eixo:Nada", "não tem objeto chamado"), ("eixo:Contorno", "não tem eixo"), ("ponto:Contorno#1", "não tem mais ponto"), ("qualquer", "parte:objeto")] {
        let e = gerar("errado", &d, &[Vista::Superior], vec![cota(errado, &para, DimKind::Horizontal)]).err().unwrap();
        assert!(e.starts_with("cota 1:") && e.contains(esperado), "{errado}: {e}");
    }
}
