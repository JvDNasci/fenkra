// SPDX-License-Identifier: LGPL-2.1-or-later
//! B612: pacote de fábrica de um projeto montado em código (duas chapas e um quadro), com os arquivos
//! abertos e conferidos: contorno e furo do DXF, volume do STEP, comprimentos do NC1 e as listas.

use fenkra_core::trabalho::Controle;
use fenkra_core::sketch::Curve;
use fenkra_core::*;
use fenkra_desenho::{Drawing, Format, Source};
use fenkra_montagem::{Assembly, NodeKind, Placement};
use fenkra_pacote::fabrica::{conferir, de_documentos, do_projeto, PecaFabrica, COM_ERRO, COMPRIMENTO_ERRADO, exige_confirmacao, gerar, gravar, nome_por_regra, regra_invalida, Grau, OpcoesFabrica, REGRA};
use fenkra_project::pacote::ler_zip;
use fenkra_project::Project;
use fenkra_solidos::{recompute, Status};
use std::f64::consts::PI;

fn s(x: &str) -> String {
    x.to_string()
}

fn perto(a: f64, b: f64, tol: f64, o: &str) {
    assert!((a - b).abs() <= tol, "{o}: {a} (esperado {b})");
}

fn retangulo(d: &mut Document, tam: [f64; 2], furo: Option<([f64; 2], f64)>) -> Id {
    let mut data = SketchData::default();
    let mut al = || d.alloc();
    data.add_rect(&mut al, [0., 0.], tam, false);
    if let Some((c, r)) = furo {
        let c = data.add_point(&mut al, c[0], c[1]);
        data.add_curve(&mut al, Curve::Circle { c, r }, false);
    }
    d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }))
}

fn chapa(nome: &str, esp: &str, tam: [f64; 2], furo: Option<([f64; 2], f64)>) -> Document {
    let mut d = Document::new(nome);
    d.sheet = Some(SheetParams { thickness: s(esp), radius: s("2"), k: s("0.44"), flat: false, ..Default::default() });
    let sk = retangulo(&mut d, tam, furo);
    d.add_feature(FeatureKind::SmWall(SmWall { sketch: sk, reverse: false, offset: String::new(), mid: false, surface: None }));
    d
}

/// Aba de 90° e 40 mm na aresta x = 100 da parede 100 × 50 × 2.
fn chapa_com_aba() -> Document {
    let mut d = chapa("Suporte", "2", [100., 50.], Some(([30., 25.], 5.)));
    d.add_feature(FeatureKind::SmFlange(SmFlange { edge: [100., 25., 2.], length: s("40"), angle: s("90"), radius: None, off1: s("0"), off2: s("0"), flip: false, relief: None, relief_kind: 0, side: 0, miter: false, min_gap: true, edge_key: None }));
    d
}

/// Quadro 600 × 400 (pelo eixo) de tubo quadrado 40 × 3 com meia esquadria.
fn quadro() -> Document {
    let mut d = Document::new("Quadro");
    let p = [[0., 0., 0.], [600., 0., 0.], [600., 400., 0.], [0., 400., 0.]];
    let paths = (0..4)
        .map(|i| CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(p[i]), b: PointRef::Fixed(p[(i + 1) % 4]), start: s("0"), end: s("0") })))
        .collect();
    d.add_feature(FeatureKind::StructMember(StructMember { paths, family: s("Tubo quadrado"), designation: s("TQ 40x3"), kind: SectionKind::TuboQuadrado, dims: vec![s("40"), s("3")], anchor: 0, angle: s("0"), off_x: s("0"), off_y: s("0"), ext1: s("0"), ext2: s("0"), corner: CornerMode::MeiaEsquadria, gap: s("0"), joints: vec![], material: String::new(), mirror: false, tube_bend: None, fit: Default::default() }));
    d
}

fn volume(d: &Document) -> f64 {
    let r = recompute(d);
    assert!(r.status.values().all(|s| matches!(s, Status::Ok)), "{}: {:?}", d.name, r.status);
    r.bodies.iter().map(|b| b.mass.volume).sum()
}

fn arquivo<'a>(z: &'a [(String, Vec<u8>)], inicio: &str, parte: &str) -> (&'a str, &'a [u8]) {
    let a = z.iter().find(|(n, _)| n.starts_with(inicio) && n.contains(parte));
    let (n, b) = a.unwrap_or_else(|| panic!("{inicio}*{parte}* ausente; tem {:?}", z.iter().map(|x| &x.0).collect::<Vec<_>>()));
    (n, b)
}

/// Largura e altura do contorno externo do DXF e os raios dos furos.
fn ler_dxf(b: &[u8]) -> ([f64; 2], Vec<f64>) {
    use fenkra_dxf::Entidade as E;
    let d = fenkra_dxf::ler(b).unwrap();
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    let mut raios = vec![];
    for i in &d.itens {
        if i.camada == fenkra_solidos::planificada::CAMADA_CONTORNO {
            let pontos = match &i.entidade {
                E::Linha(a, b) => vec![*a, *b],
                E::Polilinha { vertices, .. } => vertices.iter().map(|v| v.p).collect(),
                o => panic!("{o:?}"),
            };
            for p in pontos {
                for k in 0..2 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        }
        if i.camada == fenkra_solidos::planificada::CAMADA_FUROS {
            if let E::Circulo { raio, .. } = i.entidade {
                raios.push(raio);
            }
        }
    }
    ([hi[0] - lo[0], hi[1] - lo[1]], raios)
}

fn volume_do_step(b: &[u8]) -> f64 {
    let f = std::env::temp_dir().join(format!("fenkra_b612_{}_{}.step", std::process::id(), blake3::hash(b).to_hex()));
    std::fs::write(&f, b).unwrap();
    let v = fenkra_kernel::Shape::import_step(&f.to_string_lossy()).unwrap().mass().volume;
    let _ = std::fs::remove_file(&f);
    v
}

#[test]
fn regra_de_nome_omite_o_que_esta_vazio() {
    let campos = [("codigo", "P-1"), ("nome", "Placa"), ("rev", ""), ("esp", "2mm"), ("material", "Aço 1020"), ("qtd", "3")];
    assert_eq!(nome_por_regra(REGRA, &campos), "P-1_2mm_Aco_1020_q3");
    assert_eq!(nome_por_regra("{nome}-{qtd}", &campos), "Placa-3");
    assert_eq!(regra_invalida(REGRA), None);
    assert_eq!(regra_invalida("{codigo}_{espessura}"), Some("{espessura}".into()));
}

#[test]
fn projeto_com_duas_chapas_e_um_quadro() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // conta à mão: parede 100 × 50 × 2 com furo de raio 5; aba de 90° com raio 2 e K 0,44:
    // dobra plana = π/2 (2 + 0,44 · 2) = 4,523893; blank = 100 + 4,523893 + 40 = 144,523893
    let suporte = chapa_com_aba();
    let v_suporte = volume(&suporte);
    perto(v_suporte, 100. * 50. * 2. - PI * 25. * 2. + PI / 4. * (16. - 4.) * 50. + 40. * 2. * 50., 0.5, "volume do suporte");
    let tampa = chapa("Tampa", "3", [200., 120.], None);
    perto(volume(&tampa), 72000., 1e-3, "volume da tampa");
    // seção 40² − 34² = 444 mm²; meia esquadria mantém o volume pelo eixo: 444 · 2000
    let q = quadro();
    perto(volume(&q), 888_000., 1., "volume do quadro");

    let dir = std::env::temp_dir().join(format!("fenkra_b612_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut p = Project::create(&dir, "Bancada").unwrap();
    let ids = [p.add_document(suporte).unwrap(), p.add_document(tampa).unwrap(), p.add_document(q).unwrap()];
    for id in ids {
        p.release(id, "primeira").unwrap();
    }
    let rel = |p: &Project, id: u64| p.entry(id).unwrap().file.replace('\\', "/");
    let mut a = Assembly::new("Bancada");
    a.add_component("Quadro", NodeKind::Part { path: rel(&p, ids[2]) }, Placement::default(), None);
    a.add_component("Suporte 1", NodeKind::Part { path: rel(&p, ids[0]) }, Placement::default(), None);
    a.add_component("Suporte 2", NodeKind::Part { path: rel(&p, ids[0]) }, Placement { origin: [200., 0., 0.], ..Default::default() }, None);
    a.add_component("Tampa", NodeKind::Part { path: rel(&p, ids[1]) }, Placement::default(), None);
    std::fs::write(dir.join("bancada.fka"), a.to_json()).unwrap();
    // o suporte tem desenho no projeto; as outras ganham o automático
    let mut des = Drawing::new("Suporte", Format::A4);
    let folha = des.sheets[0].id;
    des.add_standard_set(folha, Source { path: rel(&p, ids[0]), display_state: String::new(), hidden: vec![] }, [60., 150.], 1., 60.);
    std::fs::write(dir.join("suporte.fkd"), des.to_json()).unwrap();

    let origem = do_projeto(&p, true).unwrap();
    assert_eq!(origem.pecas.len(), 3);
    let o = OpcoesFabrica::default();
    let antes = conferir(&origem, &o, &Controle::novo()).unwrap();
    assert!(!exige_confirmacao(&antes), "{antes:?}");
    let pacote = gerar(&origem, &o, &Controle::novo()).unwrap();
    assert!(!exige_confirmacao(&pacote.pendencias), "{:?}", pacote.pendencias);
    let destino = dir.join("fabrica/bancada.zip");
    gravar(&pacote, &destino).unwrap();
    let z = ler_zip(&std::fs::read(&destino).unwrap()).unwrap();
    assert_eq!(z[0].0, "manifesto.json");
    let pn: Vec<String> = ids.iter().map(|&i| p.entry(i).unwrap().pn.clone()).collect();

    // nomes pela regra: código, revisão, espessura, material e quantidade
    let (n, b) = arquivo(&z, "dxf/", &pn[0]);
    assert_eq!(n, format!("dxf/{}_revA_2mm_Aco_1020_q2.dxf", pn[0]));
    let (tam, raios) = ler_dxf(b);
    perto(tam[0], 100. + PI / 2. * 2.88 + 40., 0.01, "largura do blank");
    perto(tam[1], 50., 0.01, "altura do blank");
    assert_eq!(raios.len(), 1);
    perto(raios[0], 5., 1e-3, "raio do furo");
    let (n, b) = arquivo(&z, "dxf/", &pn[1]);
    assert_eq!(n, format!("dxf/{}_revA_3mm_Aco_1020_q1.dxf", pn[1]));
    let (tam, _) = ler_dxf(b);
    perto(tam[0].max(tam[1]), 200., 0.01, "tampa");
    perto(tam[0].min(tam[1]), 120., 0.01, "tampa");
    assert_eq!(z.iter().filter(|(n, _)| n.starts_with("dxf/")).count(), 2, "o quadro não tem DXF");

    // STEP de cada peça, com o volume conferido
    for (i, v) in [(0, v_suporte), (1, 72000.), (2, 888_000.)] {
        let (_, b) = arquivo(&z, "step/", &pn[i]);
        perto(volume_do_step(b), v, 1., "volume do STEP");
    }
    // um PDF por peça, conferido por dentro: páginas, medidas principais e material no carimbo.
    // O suporte sai do desenho do projeto (sem cotas); os outros, do automático cotado.
    for (i, medidas) in [(0, vec![]), (1, vec!["200", "120"]), (2, vec![])] {
        let (n, b) = arquivo(&z, "pdf/", &pn[i]);
        let (paginas, textos) = ler_pdf(b);
        println!("{n}: {paginas} pagina(s), textos {textos:?}");
        assert_eq!(paginas, 1, "{n}");
        for m in medidas {
            assert!(textos.iter().any(|t| t == m), "{n}: falta a medida {m} em {textos:?}");
        }
        if i < 2 {
            assert!(textos.iter().any(|t| t == "Aço 1020"), "{n}: falta o material em {textos:?}");
        }
        assert!(!textos.iter().any(|t| t.contains("INCOMPLETO")), "{n}");
    }
    // NC1: dois itens (600 e 400 pelo eixo, ponta longa 640 e 440), dois de cada
    let nc: Vec<_> = z.iter().filter(|(n, _)| n.starts_with("nc1/")).collect();
    assert_eq!(nc.len(), 2, "{:?}", nc.iter().map(|x| &x.0).collect::<Vec<_>>());
    let mut medidas: Vec<(f64, u32)> = nc
        .iter()
        .map(|(n, b)| {
            assert!(n.contains("TQ_40x3") && n.ends_with("_q2.nc1"), "{n}");
            let t = String::from_utf8_lossy(b);
            let l: Vec<&str> = t.lines().filter(|l| l.starts_with("  ")).map(str::trim).collect();
            // cabeçalho DSTV: a 6ª linha é a quantidade, a 9ª o comprimento
            (l[8].parse().unwrap(), l[5].parse().unwrap())
        })
        .collect();
    medidas.sort_by(|a, b| a.0.total_cmp(&b.0));
    perto(medidas[0].0, 440., 0.01, "travessa");
    perto(medidas[1].0, 640., 0.01, "longarina");
    assert_eq!((medidas[0].1, medidas[1].1), (2, 2));

    let pecas = String::from_utf8_lossy(arquivo(&z, "listas/", "pecas").1).to_string();
    assert!(pecas.lines().any(|l| l.starts_with(&format!("{};Suporte;A;Aço 1020;2;2;chapa;", pn[0]))), "{pecas}");
    let corte = String::from_utf8_lossy(arquivo(&z, "listas/", "corte").1).to_string();
    assert!(corte.contains(";chapa;;2;144.52;50;;Aço 1020;2"), "{corte}");
    assert_eq!(corte.lines().filter(|l| l.contains(";perfil;")).count(), 2, "{corte}");

    // pasta em vez de ZIP: os mesmos arquivos, byte a byte
    let pasta = dir.join("fabrica/pasta");
    gravar(&pacote, &pasta).unwrap();
    for (n, b) in &z {
        assert_eq!(&std::fs::read(pasta.join(n)).unwrap(), b, "{n}");
    }
    let mut na_pasta = 0;
    for e in std::fs::read_dir(&pasta).unwrap().flatten() {
        na_pasta += if e.path().is_dir() { std::fs::read_dir(e.path()).unwrap().count() } else { 1 };
    }
    assert_eq!(na_pasta, z.len());

    // falta de dado avisa antes de gerar: material vazio e peça sem revisão
    let mut sem = chapa("Sem material", "1", [50., 50.], None);
    sem.props.material = String::new();
    p.add_document(sem).unwrap();
    let origem = do_projeto(&p, false).unwrap();
    let l = conferir(&origem, &o, &Controle::novo()).unwrap();
    assert!(exige_confirmacao(&l));
    assert!(l.iter().any(|x| x.grau == Grau::Falta && x.motivo == "sem material" && x.peca.contains("Sem material")), "{l:?}");
    assert!(l.iter().any(|x| x.motivo == "peça fora das montagens: quantidade 1"), "{l:?}");
    // e a peça sem revisão liberada que a montagem não usa fica de fora do modo "só liberadas"
    assert_eq!(do_projeto(&p, true).unwrap().pecas.len(), 3);
    // cancelar não grava nada
    let c = Controle::novo();
    c.cancelar();
    assert!(gerar(&origem, &o, &c).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Quantidade de páginas e os textos escritos (WinAnsi = Latin-1) de um PDF do programa.
fn ler_pdf(b: &[u8]) -> (usize, Vec<String>) {
    let t: String = b.iter().map(|&c| c as char).collect();
    let paginas = t.split("/Count ").nth(1).and_then(|x| x.split_whitespace().next()).and_then(|x| x.parse().ok()).unwrap();
    let textos = t.lines().filter_map(|l| l.strip_suffix(") Tj ET")).filter_map(|l| l.split_once(" Tm (").map(|x| x.1.replace('\\', ""))).collect();
    (paginas, textos)
}

/// Comando em erro: os arquivos só saem marcados; corte posterior no membro: o NC1 não sai.
#[test]
fn comando_com_erro_marca_incompleto_e_nc1_errado_nao_sai() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let corte = |d: &mut Document, prof: &str| {
        let sk = retangulo(d, [50., 50.], None);
        d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Cut, extent: Extent::Blind(s(prof)), reverse: false, taper: s("0"), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
    };
    let mut ruim = chapa("Com erro", "2", [100., 80.], None);
    corte(&mut ruim, "nao_existe");
    let o = OpcoesFabrica::default();
    let origem = de_documentos("Erro", vec![PecaFabrica::solta(ruim, 1)]);
    let l = conferir(&origem, &o, &Controle::novo()).unwrap();
    assert!(l.iter().any(|x| x.motivo == COM_ERRO && x.grau == Grau::Falta), "{l:?}");
    let p = gerar(&origem, &o, &Controle::novo()).unwrap();
    for (n, _) in p.arquivos.iter().filter(|(n, _)| !n.starts_with("listas/") && n != "manifesto.json") {
        assert!(n.rsplit_once('.').unwrap().0.ends_with("_INCOMPLETO"), "{n}");
    }
    let (paginas, textos) = ler_pdf(arquivo(&p.arquivos, "pdf/", "INCOMPLETO").1);
    assert_eq!(paginas, 1);
    assert!(textos.iter().any(|t| t == "INCOMPLETO") && textos.iter().any(|t| t.starts_with("INCOMPLETO: ")), "{textos:?}");
    let m: serde_json::Value = serde_json::from_slice(&p.arquivos[0].1).unwrap();
    assert_eq!(m["incompletos"][0]["peca"], "Com erro", "{m}");

    // membro reto de 1000 em pé; um corte posterior tira 100 mm de baixo: o sólido final tem 900,
    // o comando de membro ainda diz 1000
    let mut q = Document::new("Pe cortado");
    let caminho = CurveRef::Ref(q.add_geometry(RefKind::LinePoints { a: PointRef::Fixed([0., 0., 0.]), b: PointRef::Fixed([0., 0., 1000.]), start: s("0"), end: s("0") }));
    q.add_feature(FeatureKind::StructMember(StructMember { paths: vec![caminho], family: s("Tubo quadrado"), designation: s("TQ 40x3"), kind: SectionKind::TuboQuadrado, dims: vec![s("40"), s("3")], anchor: 0, angle: s("0"), off_x: s("0"), off_y: s("0"), ext1: s("0"), ext2: s("0"), corner: CornerMode::Nenhum, gap: s("0"), joints: vec![], material: String::new(), mirror: false, tube_bend: None, fit: Default::default() }));
    // o retângulo vai de 0 a 50 e o tubo de -20 a 20: desloca o corte para pegar a seção toda
    let mut data = SketchData::default();
    let mut al = || q.alloc();
    data.add_rect(&mut al, [-50., -50.], [50., 50.], false);
    let sk = q.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
    q.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Cut, extent: Extent::Blind(s("100")), reverse: false, taper: s("0"), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
    let r = recompute(&q);
    assert!(r.status.values().all(|s| matches!(s, Status::Ok)), "{:?}", r.status);
    let origem = de_documentos("Corte", vec![PecaFabrica::solta(q, 1)]);
    let l = conferir(&origem, &o, &Controle::novo()).unwrap();
    let x = l.iter().find(|x| x.motivo == COMPRIMENTO_ERRADO).unwrap_or_else(|| panic!("{l:?}"));
    assert_eq!(x.grau, Grau::Impede);
    println!("corte posterior: {}", x.detalhe);
    assert!(x.detalhe.contains("NC1 1000.00 mm, sólido 900.00 mm"), "{}", x.detalhe);
    let p = gerar(&origem, &o, &Controle::novo()).unwrap();
    assert!(!p.arquivos.iter().any(|(n, _)| n.starts_with("nc1/")));
}
