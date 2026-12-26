// SPDX-License-Identifier: LGPL-2.1-or-later
//! B118: custo de uma chapa, de uma estrutura e de uma montagem, conferidos à mão.

use fenkra_core::*;
use fenkra_custos::{custear, Grandeza, ModeloCusto, Pendencia, PrecoCompra, PrecoMaterial, Processo, Situacao, Taxa, Valor};
use fenkra_montagem::bom::{bom, BomLevel};
use fenkra_montagem::custo::{custear_montagem, levantar, quantidades};
use fenkra_montagem::{Assembly, NodeKind, Placement};
use std::f64::consts::PI;
use std::path::Path;

fn s(x: &str) -> String {
    x.to_string()
}

fn retangulo(d: &mut Document, plano: PlaneRef, a: [f64; 2], b: [f64; 2]) -> Id {
    let mut data = SketchData::default();
    {
        let mut al = || d.alloc();
        data.add_rect(&mut al, a, b, false);
    }
    d.add_feature(FeatureKind::Sketch(Sketch { plane: plano, data }))
}

/// Chapa 100 × 50 × 2, raio 2 e K 0,44, com uma aba de 20 a 90° e um furo de Ø10.
fn chapa() -> Document {
    let mut d = Document::new("Suporte");
    d.props.pn = "CH-01".into();
    d.sheet = Some(SheetParams { thickness: s("2"), radius: s("2"), k: s("0.44"), flat: false, ..Default::default() });
    let sk = retangulo(&mut d, PlaneRef::Origin(OriginPlane::XY), [0., 0.], [100., 50.]);
    d.add_feature(FeatureKind::SmWall(SmWall { sketch: sk, reverse: false, offset: String::new(), mid: false, surface: None }));
    d.add_feature(FeatureKind::SmFlange(SmFlange { edge: [100., 25., 2.], length: s("20"), angle: s("90"), radius: None, off1: s("0"), off2: s("0"), flip: false, relief: None, relief_kind: 0, side: 0, miter: false, min_gap: true, edge_key: None }));
    let topo = d.add_offset_plane(PlaneRef::Origin(OriginPlane::XY), "2");
    let mut data = SketchData::default();
    {
        let mut al = || d.alloc();
        let c = data.add_point(&mut al, 30., 25.);
        data.add_curve(&mut al, fenkra_core::sketch::Curve::Circle { c, r: 5. }, false);
    }
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Datum(topo), data }));
    d.add_feature(FeatureKind::SmCut(SmCut { sketch: sk, mode: 0, offset: s(""), draft: s("0"), height: s("0"), flip: true, normal_face: false, passagem: None }));
    d
}

fn membro(d: &mut Document, y: f64, comprimento: f64, material: &str) {
    let l = CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed([0., y, 0.]), b: PointRef::Fixed([comprimento, y, 0.]), start: s("0"), end: s("0") }));
    d.add_feature(FeatureKind::StructMember(StructMember {
        paths: vec![l],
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
        corner: CornerMode::Nenhum,
        gap: s("0"),
        joints: vec![],
        material: material.into(),
        mirror: false,
        tube_bend: None,
        fit: Default::default(),
    }));
}

/// Dois tubos 40x3 de 300 mm em aço 1020 e um de 200 mm em inox.
fn estrutura() -> Document {
    let mut d = Document::new("Quadro");
    d.props.pn = "ES-01".into();
    membro(&mut d, 0., 300., "");
    membro(&mut d, 100., 300., "");
    membro(&mut d, 200., 200., "Aço inox 304");
    d
}

fn parafuso() -> Document {
    let mut d = Document::new("Parafuso M8");
    d.props.pn = "PF-08".into();
    d.props.part_type = PartType::Comprada;
    d
}

fn modelo() -> ModeloCusto {
    let mat = |material: &str, preco| PrecoMaterial { material: material.into(), preco: Taxa(preco), ..Default::default() };
    let pr = |nome: &str, por, preparo_min, min_por_unidade, maquina| Processo { nome: nome.into(), por, preparo_min, min_por_unidade, hora_maquina: Taxa(maquina), hora_homem: Taxa(0), ativo: true, exemplo: false };
    ModeloCusto {
        perda_pct: 10.,
        margem_pct: 20.,
        percentuais_exemplo: false,
        materiais: vec![mat("Aço 1020", 100_000), mat("Aço inox 304", 400_000)],
        processos: vec![pr("Laser", Grandeza::CorteM, 6., 2., 1_200_000), pr("Dobradeira", Grandeza::Dobra, 12., 1., 600_000), pr("Serra", Grandeza::Barra, 10., 5., 600_000), pr("Solda", Grandeza::SoldaM, 5., 10., 600_000)],
        ..ModeloCusto::de_exemplo()
    }
}

fn perto(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} esperado {b}");
}

#[test]
fn chapa_dobrada_conferida_a_mao() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let q = quantidades(&chapa());
    assert!(q.falhas.is_empty(), "{:?}", q.falhas);
    // blank: 100 + π/2 × (2 + 0,44 × 2) + 20 = 124,5239 por 50
    let x = 100. + PI / 2. * 2.88 + 20.;
    let area = x * 50. - PI * 25.;
    perto(q.usos[0].area_m2.unwrap(), area * 1e-6, 1e-8);
    // 6147,65 mm² × 2 mm × 7,87 g/cm³ = 0,09676 kg
    perto(q.usos[0].massa_kg.unwrap(), area * 2. * 7.87e-6, 1e-5);
    // corte: 2 × (124,5239 + 50) + π × 10 = 380,46 mm
    perto(q.corte_m, (2. * (x + 50.) + PI * 10.) / 1000., 2e-5);
    assert_eq!((q.dobras, q.perfuracoes, q.furos_no_corte, q.furos), (1, 2, 1, 0));

    // lote de 10:
    // material 0,96764 kg × 1,10 = 1,06441 kg × 10,00 = 10,64
    // laser 6 + 3,8046 m × 2 = 13,6093 min = 0,226821 h × 120,00 = 27,22
    // dobra 12 + 10 × 1 = 22 min = 0,366667 h × 60,00 = 22,00
    // custo 59,86; margem 20% = 11,97; preço 71,83
    let c = custear(&q, 10, &modelo());
    assert_eq!(c.linhas.iter().map(|l| l.valor.0).collect::<Vec<_>>(), vec![1064, 2722, 2200], "{c:?}");
    assert_eq!((c.custo(), c.margem(), c.preco()), (Some(Valor(5986)), Some(Valor(1197)), Some(Valor(7183))));
}

#[test]
fn estrutura_conferida_a_mao_com_preco_por_metro_e_por_quilo() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let q = quantidades(&estrutura());
    assert!(q.falhas.is_empty(), "{:?}", q.falhas);
    assert_eq!((q.barras, q.usos.len(), q.dobras), (3, 2, 0));
    let aco = q.usos.iter().find(|u| u.material == "Aço 1020").unwrap();
    // seção 40² − 34² = 444 mm²; 2 × 300 mm × 7,87 = 2,0966 kg
    perto(aco.massa_kg.unwrap(), 444. * 600. * 7.87e-6, 1e-4);
    perto(aco.comprimento_m.unwrap(), 0.6, 1e-6);
    let inox = q.usos.iter().find(|u| u.material == "Aço inox 304").unwrap();
    perto(inox.massa_kg.unwrap(), 444. * 200. * 8e-6, 1e-4);

    // o tubo de aço tem preço por metro para o perfil: 25,00/m
    let mut m = modelo();
    m.materiais.push(PrecoMaterial { material: "Aço 1020".into(), perfil: aco.perfil.clone(), por: fenkra_custos::Base::M, preco: Taxa(250_000), ..Default::default() });
    let c = custear(&q, 1, &m);
    let v = |u: &str| c.linhas.iter().find(|l| l.unidade == u).unwrap().valor;
    // 0,6 m × 1,10 × 25,00 = 16,50; 0,7104 kg × 1,10 × 40,00 = 31,26; serra 10 + 3 × 5 = 25 min × 60,00/h = 25,00
    assert_eq!((v("m"), v("kg"), v("h")), (Valor(1650), Valor(3126), Valor(2500)));
    assert_eq!(c.custo(), Some(Valor(7276)));
}

#[test]
fn solda_da_lista_vira_metro_e_sem_processo_fica_pendente() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // tubo em pé com placa no alto e cordão no contorno de 160 mm
    let mut d = Document::new("Pé");
    let l = CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed([0., 0., 0.]), b: PointRef::Fixed([0., 0., 500.]), start: s("0"), end: s("0") }));
    membro(&mut d, 0., 1., "");
    let ultimo = d.features.last_mut().unwrap();
    let FeatureKind::StructMember(m) = &mut ultimo.kind else { panic!() };
    m.paths = vec![l];
    d.add_feature(FeatureKind::StructPlate(StructPlate::nova([0., 0., 500.], "8", "5")));
    let mut w = StructWeld::novo("5");
    for p in [[20., 0., 250.], [-20., 0., 250.], [0., 20., 250.], [0., -20., 250.]] {
        w.adicionar(p, None);
    }
    w.picking_b = true;
    w.adicionar([22., 0., 500.], None);
    d.add_feature(FeatureKind::StructWeld(w));
    let q = quantidades(&d);
    assert!(q.falhas.is_empty(), "{:?}", q.falhas);
    perto(q.solda_m, 0.16, 1e-5);
    assert_eq!((q.barras, q.usos.len()), (1, 2), "tubo e placa: {:?}", q.usos);
    let mut m = modelo();
    assert!(custear(&q, 1, &m).custo().is_some());
    m.processos.retain(|p| p.por != Grandeza::SoldaM);
    assert_eq!(custear(&q, 1, &m).pendencias, vec![Pendencia::SemProcesso(Grandeza::SoldaM)]);
}

#[test]
fn comando_em_erro_deixa_a_peca_pendente() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = chapa();
    d.add_feature(FeatureKind::SmFlange(SmFlange { edge: [9999., 0., 0.], length: s("nada"), angle: s("90"), radius: None, off1: s("0"), off2: s("0"), flip: false, relief: None, relief_kind: 0, side: 0, miter: false, min_gap: true, edge_key: None }));
    let q = quantidades(&d);
    assert!(!q.falhas.is_empty());
    assert!(custear(&q, 1, &modelo()).pendente());
}

fn montagem(dir: &Path) -> Assembly {
    for (n, d) in [("chapa.fkp", chapa()), ("quadro.fkp", estrutura()), ("parafuso.fkp", parafuso())] {
        std::fs::write(dir.join(n), d.to_json()).unwrap();
    }
    let por = |a: &mut Assembly, nome: &str, arquivo: &str, n: usize| {
        for _ in 0..n {
            let kind = if arquivo.ends_with("fka") { NodeKind::SubAssembly { path: arquivo.into() } } else { NodeKind::Part { path: arquivo.into() } };
            a.add_component(nome, kind, Placement::default(), None);
        }
    };
    // subconjunto: 1 chapa e 4 parafusos; topo: 3 subconjuntos, 1 quadro e 1 chapa
    let mut sub = Assembly::new("Apoio");
    por(&mut sub, "Suporte", "chapa.fkp", 1);
    por(&mut sub, "Parafuso", "parafuso.fkp", 4);
    std::fs::write(dir.join("apoio.fka"), sub.to_json()).unwrap();
    let mut a = Assembly::new("Mesa");
    por(&mut a, "Apoio", "apoio.fka", 3);
    por(&mut a, "Quadro", "quadro.fkp", 1);
    por(&mut a, "Suporte", "chapa.fkp", 1);
    a
}

#[test]
fn montagem_soma_quantidades_e_o_total_e_o_mesmo_em_todo_nivel() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dir = std::env::temp_dir().join(format!("fenkra_b118_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let a = montagem(&dir);
    let p = levantar(&a, Some(&dir), None).unwrap();
    let qtd = |k: &str| p.iter().find(|x| x.key == k).unwrap().qtd;
    assert_eq!((qtd("chapa.fkp"), qtd("parafuso.fkp"), qtd("quadro.fkp")), (4, 12, 1));
    assert_eq!(p.iter().find(|x| x.key == "parafuso.fkp").unwrap().quantidades.situacao, Situacao::Comprada);

    // sem preço do parafuso: pendente, e o conjunto que o contém também
    let mut m = modelo();
    let c = custear_montagem(&p, 1, &m);
    assert_eq!(c.pendentes(), 1);
    let topo = bom(&a, Some(&dir), BomLevel::Topo);
    let l = c.por_linha(Some(&dir), &topo);
    let linha = |nome: &str| &l[topo.iter().position(|r| r.name == nome).unwrap()];
    assert_eq!((linha("Apoio").custo, linha("Apoio").pendentes.clone()), (None, vec!["Parafuso".to_string()]));
    assert!(linha("Quadro").custo.is_some());

    // 12 parafusos × 0,35 = 4,20
    m.comprados.push(PrecoCompra { item: "PF-08".into(), preco: Taxa(3_500), exemplo: false });
    let c = custear_montagem(&p, 1, &m);
    assert_eq!(c.pendentes(), 0);
    // chapa, 4 peças: 0,42576 kg × 10 = 4,26; laser 6 + 1,52185 × 2 = 9,0437 min = 18,09; dobra 16 min = 16,00 → 38,35
    // quadro: 2,30622 kg × 10 = 23,06; inox 31,26; serra 25,00 → 79,32
    let de = |k: &str| c.pecas.iter().find(|x| x.peca.key == k).unwrap().custo.custo().unwrap();
    assert_eq!((de("chapa.fkp"), de("quadro.fkp"), de("parafuso.fkp")), (Valor(3835), Valor(7932), Valor(420)));
    assert_eq!(c.custo(), Valor(12187));
    for nivel in BomLevel::ALL {
        let rows = bom(&a, Some(&dir), nivel);
        let l = c.por_linha(Some(&dir), &rows);
        let soma: i64 = rows.iter().zip(&l).filter(|(r, _)| r.depth == 0).map(|(_, x)| x.custo.unwrap().0).sum();
        assert_eq!(soma, 12187, "{nivel:?}");
        // as linhas de dentro somam o subconjunto delas
        for (i, r) in rows.iter().enumerate().filter(|(_, r)| r.sub) {
            let filhos: i64 = rows.iter().zip(&l).skip(i + 1).take_while(|(x, _)| x.depth > r.depth).filter(|(x, _)| x.depth == r.depth + 1).map(|(_, x)| x.custo.unwrap().0).sum();
            if nivel == BomLevel::Estruturada {
                assert_eq!(filhos, l[i].custo.unwrap().0);
            }
        }
    }
    // dois conjuntos dividem o preparo: custam menos que o dobro
    assert!(custear_montagem(&p, 2, &m).custo().0 < 2 * 12187);

    // arquivo que sumiu: pendente, e não um item a menos
    std::fs::remove_file(dir.join("apoio.fka")).unwrap();
    std::fs::remove_file(dir.join("quadro.fkp")).unwrap();
    let c = custear_montagem(&levantar(&a, Some(&dir), None).unwrap(), 1, &m);
    assert_eq!(c.pendentes(), 2, "{:?}", c.pecas.iter().map(|p| (&p.peca.nome, &p.custo.pendencias)).collect::<Vec<_>>());
    let ctl = fenkra_core::trabalho::Controle::novo();
    ctl.cancelar();
    assert!(levantar(&a, Some(&dir), Some(&ctl)).is_none());
    std::fs::remove_dir_all(&dir).ok();
}
