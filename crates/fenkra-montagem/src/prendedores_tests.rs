// SPDX-License-Identifier: LGPL-2.1-or-later
use super::*;
use crate::conjuntos::{self, disponiveis};
use crate::dinamica::Contato;
use crate::prendedores_conta::{analisar, fub_da_classe, Dados, Relatorio};
use fenkra_core::{sketch::Curve, BoolOp, Document, Extent, Extrude, FeatureKind, Hole, HoleKind, OriginPlane, PlaneRef, Sketch, SketchData};
use fenkra_solidos::biblioteca;
use fenkra_solidos::st_verifica_solda::Estado;
use std::path::PathBuf;

const Z: V3 = [0., 0., 1.];

fn lib() -> &'static Biblioteca {
    biblioteca::publica()
}

fn perto(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} contra {b}");
}

/// Chapa de `lo` a `hi` com espessura `esp` e furos de diâmetro `d` nos pontos.
fn chapa(lo: [f64; 2], hi: [f64; 2], esp: f64, furos: &[[f64; 2]], d: f64, material: &str) -> Document {
    let mut doc = Document::new("Chapa");
    doc.props.material = material.into();
    let mut n = 7_800_000u64;
    let mut al = || {
        n += 1;
        Id(n)
    };
    let mut s = SketchData::default();
    s.add_rect(&mut al, lo, hi, false);
    let sb = doc.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data: s }));
    doc.add_feature(FeatureKind::Extrude(Extrude { sketch: sb, op: BoolOp::Add, extent: Extent::Blind(esp.to_string()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
    if furos.is_empty() {
        return doc;
    }
    let topo = doc.add_offset_plane(PlaneRef::Origin(OriginPlane::XY), &esp.to_string());
    let mut c = SketchData::default();
    for q in furos {
        let p = c.add_point(&mut al, q[0], q[1]);
        c.add_curve(&mut al, Curve::Point { p }, false);
    }
    let sc = doc.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Datum(topo), data: c }));
    doc.add_feature(FeatureKind::Hole(Hole { sketch: sc, kind: HoleKind::Simples, diameter: d.to_string(), depth: Extent::ThroughAll, thread: None, thread_modeled: false, standard: None, points: vec![], dir: None, reverse: false, tip: None, taper: "0".into(), left_hand: false, extra: Default::default() }));
    doc
}

struct Cena {
    a: Assembly,
    cache: PartCache,
    dir: PathBuf,
    ids: Vec<Id>,
    conj: Id,
}

/// Peças empilhadas em z, a primeira fixa, com um conjunto em todos os furos.
fn cena(nome: &str, pecas: &[(&str, &Document, f64)], familia: &str, tamanho: &str) -> Cena {
    let dir = crate::fixadores::tests::pasta(&format!("prend_{nome}"));
    let mut a = Assembly::new("t");
    let mut ids = vec![];
    for (n, doc, z) in pecas {
        let arq = format!("{n}.fkp");
        std::fs::write(dir.join(&arq), doc.to_json()).unwrap();
        ids.push(a.add_component(n, NodeKind::Part { path: arq }, Placement { origin: [0., 0., *z], ..Default::default() }, None));
    }
    a.node_mut(ids[0]).unwrap().fixed = true;
    let mut c = Cena { a, cache: PartCache::default(), dir, ids, conj: Id(0) };
    let furos = disponiveis(&c.a, &c.dir, &mut c.cache);
    c.conj = conjuntos::criar(&mut c.a, "Conjunto");
    let mut q = c.a.conjuntos[0].clone();
    q.acrescentar(&mut c.a, furos.into_iter().filter(|f| f.diametro.is_some()).map(|f| (f.tipo, None)));
    if lib().familia(familia).unwrap().tipo == TipoFixador::Rebite {
        (q.superior, q.inferior) = (vec![], vec![]);
    }
    c.a.conjuntos[0] = q;
    c.trocar(familia, tamanho);
    c
}

impl Cena {
    fn trocar(&mut self, familia: &str, tamanho: &str) {
        let q = &mut self.a.conjuntos[0];
        (q.familia, q.tamanho) = (familia.into(), tamanho.into());
        let r = conjuntos::sincronizar(&mut self.a, &self.dir, &mut self.cache, lib(), self.conj);
        assert!(r.diagnosticos.iter().all(|d| d.nivel != crate::pilhas::Nivel::Erro), "{:?}", r.diagnosticos);
    }
    fn ver(&mut self, p: &Pedido, d: &Dados) -> Relatorio {
        analisar(&self.a, &self.dir, &mut self.cache, lib(), Grupo::Conjunto(self.conj), p, d).unwrap()
    }
}

fn sem_peso(cargas: Vec<Carga>) -> Pedido {
    Pedido { cargas, cenario: Cenario { gravidade: [0.; 3], ..Default::default() }, ..Default::default() }
}

const QUATRO: [[f64; 2]; 4] = [[-30., -30.], [30., -30.], [30., 30.], [-30., 30.]];

/// Quatro parafusos em 60 × 60 com 1000 N a 100 mm do centro. Cada um leva 1000/4 = 250 N direto; o momento
/// de 100 000 N·mm dividido por Σr² = 4·(30² + 30²) = 7200 mm² dá 13,889 N por mm de distância, 416,67 N em cada
/// eixo. O mais carregado soma 250 + 416,67 de um lado e 416,67 do outro: 786,2 N.
#[test]
fn corte_excentrico_em_quatro_bate_com_a_mao() {
    let ps: Vec<(V3, f64)> = QUATRO.iter().map(|q| ([q[0], q[1], 0.], 64.)).collect();
    let (f, sobra) = repartir(&ps, Z, [0., 1000., 0.], [0., 0., 100_000.]);
    perto(sobra, 0., 1e-6);
    let pior = f.iter().map(|x| norm(*x)).fold(0., f64::max);
    perto(pior, (666.6667f64).hypot(416.6667), 1e-2);
    // a soma é a resultante, em força e em momento
    let s = f.iter().fold([0.; 3], |s, x| soma(s, *x));
    perto(norm(sub(s, [0., 1000., 0.])), 0., 1e-9);
    let m = f.iter().zip(&ps).fold([0.; 3], |s, (x, p)| soma(s, cross(p.0, *x)));
    perto(norm(sub(m, [0., 0., 100_000.])), 0., 1e-6);
}

/// Momento de 100 000 N·mm que abre a união: 100 000·30/(4·30²) = 833,3 N de tração num lado e o mesmo de
/// aperto no outro. Numa linha só, o momento em torno dela sobra inteiro.
#[test]
fn momento_vira_tracao_e_linha_unica_nao_segura() {
    let ps: Vec<(V3, f64)> = QUATRO.iter().map(|q| ([q[0], q[1], 0.], 64.)).collect();
    let (f, sobra) = repartir(&ps, Z, [0.; 3], [100_000., 0., 0.]);
    perto(sobra, 0., 1e-6);
    for (x, q) in f.iter().zip(QUATRO) {
        perto(x[2], 833.3333 * q[1].signum(), 1e-2);
        perto(x[0].hypot(x[1]), 0., 1e-9);
    }
    let linha: Vec<(V3, f64)> = [-30., 0., 30.].iter().map(|x| ([*x, 0., 0.], 64.)).collect();
    perto(repartir(&linha, Z, [0.; 3], [100_000., 0., 0.]).1, 100_000., 1e-3);
    perto(repartir(&linha, Z, [0.; 3], [0., 100_000., 0.]).1, 0., 1e-3);
}

/// A mesma carga pela montagem inteira: chapa fixa, chapa solta e quatro M8 classe 8.8. Corte por parafuso:
/// 0,4·50,265·800/1,35 = 11 915 N; com 1,5 de majoração o pior usa 1,5·786,2/11 915 = 9,9 %.
#[test]
fn montagem_com_carga_excentrica_fecha_com_a_formula() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let base = chapa([-60., -60.], [60., 60.], 10., &QUATRO, 9., "ASTM A36");
    let solta = chapa([-60., -60.], [140., 60.], 8., &QUATRO, 9., "ASTM A36");
    let mut c = cena("quatro", &[("A", &base, 0.), ("B", &solta, 10.)], "iso4762", "M8");
    let carga = Carga { comp: c.ids[1], ponto: [100., 0., 10.], forca: [0., 1000., 0.], momento: [0.; 3] };
    let p = sem_peso(vec![carga]);
    let r = c.ver(&p, &Dados::default());
    assert_eq!(*r.estado(), Estado::Verificada, "{r:#?}");
    assert_eq!(r.prendedores.len(), 4);
    let pior = r.prendedores.iter().map(|x| x.corte).fold(0., f64::max);
    perto(pior, 786.17, 0.05);
    perto(r.forcas.casos[0].esforcos[0].0[1], -1000., 1e-3);
    // a reta passa a 100 mm do centro e no plano das chapas: nenhuma tração
    assert!(r.prendedores.iter().all(|x| x.tracao < 0.01), "{r:#?}");
    let corte: &String = r.prendedores.iter().flat_map(|x| &x.contas).find(|x| x.starts_with("corte") && x.contains("1179 N de 11915 N")).unwrap();
    assert!(corte.contains("NBR 8800"), "{corte}");
    // chapa de 8 mm: 2,4·8·8·400/1,35 = 45 511 N
    assert!(r.prendedores.iter().flat_map(|x| &x.contas).any(|x| x.starts_with("esmagamento em B") && x.contains("de 45511 N")), "{r:#?}");

    // parafuso menor: a conta muda sozinha, na razão das áreas
    let antes = r.prendedores.iter().filter_map(|x| x.aproveitamento).fold(0., f64::max);
    c.trocar("iso4762", "M6");
    let m6 = c.ver(&p, &Dados::default());
    let depois = m6.prendedores.iter().filter_map(|x| x.aproveitamento).fold(0., f64::max);
    perto(depois / antes, 64. / 36., 1e-3);
    assert!(m6.sugestao.as_ref().is_some_and(|s| !s.atual && s.aproveitamento <= 1.), "{:?} {:?}", m6.sugestao, m6.sem_sugestao);

    // M3 no furo de 9 mm: acha as chapas, mostra a força e diz que o furo não serve
    c.trocar("iso4762", "M3");
    let m3 = c.ver(&p, &Dados::default());
    assert!(matches!(m3.estado(), Estado::NaoVerificada(m) if m.contains("furo de 9.0 mm")), "{m3:#?}");
    perto(m3.prendedores.iter().map(|x| x.corte).fold(0., f64::max), 786.17, 0.05);
    c.trocar("iso4762", "M6");

    // 100 vezes a carga reprova, e a sugestão some ou é maior
    let forte = sem_peso(vec![Carga { forca: [0., 40_000., 0.], ..p.cargas[0].clone() }]);
    let x = c.ver(&forte, &Dados::default());
    assert_eq!(*x.estado(), Estado::Reprovada);
    assert!(x.sugestao.as_ref().is_none_or(|s| s.tamanho != "M6"), "{:?}", x.sugestao);
}

/// Força para fora, a 100 mm do centro dos parafusos: 1000/4 de tração direta mais 100 000·30/(4·30²).
#[test]
fn carga_que_abre_a_uniao_traciona_e_pede_porca_com_classe() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let base = chapa([-60., -60.], [60., 60.], 10., &QUATRO, 9., "ASTM A36");
    let solta = chapa([-60., -60.], [140., 60.], 8., &QUATRO, 9., "ASTM A36");
    let mut c = cena("abre", &[("A", &base, 0.), ("B", &solta, 10.)], "iso4762", "M8");
    let p = sem_peso(vec![Carga { comp: c.ids[1], ponto: [100., 0., 18.], forca: [0., 0., 1000.], momento: [0.; 3] }]);
    let r = c.ver(&p, &Dados::default());
    let t = r.prendedores.iter().map(|x| x.tracao).fold(0., f64::max);
    perto(t, 250. + 833.33, 0.1);
    assert_eq!(*r.estado(), Estado::Verificada, "{r:#?}");
    assert!(r.avisos.iter().any(|a| a.contains("alavanca")), "{:?}", r.avisos);
    // porca sem classe na biblioteca: a tração não fecha
    c.a.conjuntos[0].inferior = vec![ItemPilha { familia: "iso4035".into(), tamanho: None }];
    c.trocar("iso4762", "M8");
    assert!(matches!(c.ver(&p, &Dados::default()).estado(), Estado::NaoVerificada(m) if m.contains("porca")));
}

/// Chapa de 120 × 200 × 10 pendurada por dois M8, com a gravidade em −y: cada um leva metade do peso. O
/// peso a 5 mm do plano de encontro faz um momento pequeno, que fica com as chapas e vira aviso.
#[test]
fn peca_pendurada_divide_o_proprio_peso() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dois = [[-30., 0.], [30., 0.]];
    let base = chapa([-60., -30.], [60., 30.], 10., &dois, 9., "ASTM A36");
    let solta = chapa([-60., -180.], [60., 20.], 10., &dois, 9., "ASTM A36");
    let mut c = cena("pendura", &[("A", &base, 0.), ("B", &solta, 10.)], "iso4762", "M8");
    let p = Pedido { cenario: Cenario { gravidade: [0., -9806.65, 0.], ..Default::default() }, ..Default::default() };
    let r = c.ver(&p, &Dados::default());
    let furo = std::f64::consts::PI * 81. / 4. * 10. * 2.;
    let peso = (120. * 200. * 10. - furo) * 7.85e-6 * 9.80665;
    for x in &r.prendedores {
        perto(x.corte, peso / 2., 0.02);
    }
    assert_eq!(*r.estado(), Estado::Verificada, "{r:#?}");
    assert!(r.avisos.iter().any(|a| a.contains("sobreposição")), "{:?}", r.avisos);
    // a borda é a de cima: 20 mm do centro, 15,5 livres; 1,2·15,5·10·400/1,35 = 55 111 N
    assert!(r.prendedores[0].contas.iter().any(|x| x.starts_with("rasgo até a borda em B") && x.contains("de 55111 N")), "{:?}", r.prendedores[0].contas);
}

#[test]
fn dado_que_falta_nunca_passa() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let base = chapa([-60., -60.], [60., 60.], 10., &QUATRO, 9., "ASTM A36");
    let solta = chapa([-60., -60.], [60., 60.], 8., &QUATRO, 9., "ABS");
    let mut c = cena("falta", &[("A", &base, 0.), ("B", &solta, 10.)], "iso4014", "M8");
    let p = sem_peso(vec![Carga { comp: c.ids[1], ponto: [0., 0., 10.], forca: [100., 0., 0.], momento: [0.; 3] }]);
    let Estado::NaoVerificada(m) = c.ver(&p, &Dados::default()).estado().clone() else { panic!("devia faltar dado") };
    assert!(m.contains("ISO 4014") && m.contains("ABS"), "{m}");
    // informando os dois, fecha
    let d = Dados { classe: Some("8.8".into()), materiais: [(c.ids[1], "6061-T6".to_string())].into(), ..Default::default() };
    assert_eq!(*c.ver(&p, &d).estado(), Estado::Verificada);
    // só o aperto, sem atrito, também não fecha
    let e = Dados { aperto: Some(15_000.), ..d.clone() };
    assert!(matches!(c.ver(&p, &e).estado(), Estado::NaoVerificada(m) if m.contains("atrito")));
    let e = Dados { atrito: Some(0.2), ..e };
    let r = c.ver(&p, &e);
    assert!(r.prendedores[0].contas.iter().any(|x| x.starts_with("escorregamento") && x.contains("de 3000 N")), "{r:#?}");
    // sem carga nenhuma não há prova de que aguenta
    assert!(matches!(c.ver(&sem_peso(vec![]), &d).estado(), Estado::NaoVerificada(m) if m.contains("nenhuma carga")));
}

/// Uma restrição a mais prende a chapa por outro lado: a conta não pode dizer que passou.
#[test]
fn carga_com_dois_caminhos_nao_e_verificada() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let q = [[0., -20.], [0., 20.]];
    let base = chapa([-60., -60.], [60., 60.], 10., &q, 9., "ASTM A36");
    let teto = chapa([-60., -60.], [60., 60.], 10., &[], 9., "ASTM A36");
    let mut c = cena("dois", &[("A", &base, 0.), ("B", &base, 10.), ("C", &teto, 60.)], "iso4762", "M8");
    c.a.node_mut(c.ids[2]).unwrap().fixed = true;
    let (b, cc) = (c.ids[1], c.ids[2]);
    prender(&mut c.a, cc, b, [0., 0., 40.], Z);
    let p = sem_peso(vec![Carga { comp: b, ponto: [0., 0., 10.], forca: [100., 0., 0.], momento: [0.; 3] }]);
    assert!(matches!(c.ver(&p, &Dados::default()).estado(), Estado::NaoVerificada(m) if m.contains("outro caminho")));
    let so = Pedido { so_carga: true, ..p };
    assert_eq!(*c.ver(&so, &Dados::default()).estado(), Estado::Verificada);
}

/// Dois rebites AN470-4 de liga 2117 em chapa 2024-T3 de 1,016 mm com 300 N: 150 N em cada. Corte de 386,448
/// lbf = 1719 N e última de 1,5·150 = 225 N: 13,1 %.
#[test]
fn rebite_usa_a_conta_da_junta_rebitada() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let q = [[0., -8.], [0., 8.]];
    let ch = chapa([-20., -20.], [20., 20.], 1.016, &q, 3.2, "2024-T3");
    let mut c = cena("rebite", &[("A", &ch, 0.), ("B", &ch, 1.016)], "an470", "AN470-4");
    let p = sem_peso(vec![Carga { comp: c.ids[1], ponto: [0., 0., 1.016], forca: [300., 0., 0.], momento: [0.; 3] }]);
    assert!(matches!(c.ver(&p, &Dados::default()).estado(), Estado::NaoVerificada(m) if m.contains("liga")));
    c.a.conjuntos[0].classe = Some("2117".into());
    let r = c.ver(&p, &Dados::default());
    assert_eq!(*r.estado(), Estado::Verificada, "{r:#?}");
    perto(r.prendedores[0].corte, 150., 0.01);
    perto(r.aproveitamento().unwrap(), 225. / 1719.0, 1e-3);
}

/// Um braço articulado cai e bate no chão, com a ponta parafusada nele: o repouso, o movimento e a pancada
/// entram como casos, e a pancada pede muito mais que o peso.
#[test]
fn movimento_e_pancada_viram_casos() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let furos = [[80., -10.], [80., 10.], [110., -10.], [110., 10.]];
    let chao = chapa([-20., -40.], [200., 40.], 10., &[], 5., "Aço 1020");
    let braco = chapa([0., -20.], [120., 20.], 10., &furos, 6.6, "Aço 1020");
    let ponta = chapa([70., -20.], [180., 20.], 6., &furos, 6.6, "Aço 1020");
    let mut c = cena("queda", &[("Chao", &chao, -40.), ("Braco", &braco, 0.), ("Ponta", &ponta, 10.)], "iso4762", "M6");
    let (chao, braco) = (c.ids[0], c.ids[1]);
    let o = [0., 0., 5.];
    let f = |z: f64| JFrame { o: [0., 0., o[2] - z], z: [0., 1., 0.], x: [1., 0., 0.] };
    c.a.add_joint(JointKind::Revolute, JRef { comp: chao, frame: f(-40.) }, JRef { comp: braco, frame: f(0.) });
    let cenario = Cenario { contatos: vec![Contato { a: chao, b: braco, atrito: 0., restituicao: 0. }], ..Default::default() };
    let p = Pedido { cenario, movimento: Some((0.15, 30)), ..Default::default() };
    let r = c.ver(&p, &Dados::default());
    let nomes: Vec<&str> = r.forcas.casos.iter().map(|x| x.nome.as_str()).collect();
    assert!(nomes.contains(&"parado") && nomes.contains(&"movimento"), "{nomes:?}");
    assert!(nomes.iter().any(|n| n.starts_with("batida entre")), "{nomes:?} {:?}", r.forcas.motivos);
    let maior = |n: &str| r.forcas.casos.iter().filter(|x| x.nome.starts_with(n)).map(|x| norm(x.esforcos[0].0)).fold(0., f64::max);
    assert!(maior("batida") > 5. * maior("parado"), "{} e {}", maior("batida"), maior("parado"));
}

#[test]
fn classe_vira_resistencia() {
    assert_eq!(["4.8", "8.8", "10.9", "12.9", "A2-70", "A4-80"].map(|c| fub_da_classe(c)), [400., 800., 1000., 1200., 700., 800.].map(Some));
    assert_eq!(["200 HV", "8", "", "aço"].map(|c| fub_da_classe(c)), [None; 4]);
}
