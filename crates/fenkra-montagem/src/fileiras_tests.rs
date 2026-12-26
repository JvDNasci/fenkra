// SPDX-License-Identifier: LGPL-2.1-or-later
use super::*;
use fenkra_core::{BoolOp, Document, Extent, Extrude, FeatureKind, OriginPlane, PlaneRef, PrimKind, Primitive, Sketch, SketchData};
use fenkra_solidos::biblioteca::publica;
use fenkra_solidos::{hole_table, FormaFuro};
use std::f64::consts::PI;

#[path = "fileiras_extras_tests.rs"]
mod extras;

fn pasta(nome: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("fenkra_fileira_{nome}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn extrusao(d: &mut Document, lo: [f64; 2], hi: [f64; 2], h: f64, op: BoolOp) {
    let mut n = 7_900_000u64 + d.features.len() as u64 * 100;
    let mut al = || {
        n += 1;
        Id(n)
    };
    let mut s = SketchData::default();
    s.add_rect(&mut al, lo, hi, false);
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data: s }));
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op, extent: Extent::Blind(num(h)), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
}

fn cilindro(d: &mut Document, r: f64, h: f64, op: BoolOp) {
    d.add_feature(FeatureKind::Primitive(Primitive { kind: PrimKind::Cilindro, plane: PlaneRef::Origin(OriginPlane::XY), a: num(r), b: num(h), c: "0".into(), d: "0".into(), op }));
}

/// Tubo de eixo Z, raio de fora `r`, parede `esp`, de z = 0 a `h`.
fn tubo(r: f64, esp: f64, h: f64) -> Document {
    let mut d = Document::new("Tubo");
    cilindro(&mut d, r, h, BoolOp::Add);
    cilindro(&mut d, r - esp, h, BoolOp::Cut);
    d
}

/// Painel curvo: o pedaço do tubo com x > 0 e |y| ≤ `meia`.
fn painel(r: f64, esp: f64, h: f64, meia: f64) -> Document {
    let mut d = tubo(r, esp, h);
    extrusao(&mut d, [1., -meia], [r + 10., meia], h, BoolOp::Intersect);
    d
}

fn chapa(l: f64, w: f64, esp: f64) -> Document {
    let mut d = Document::new("Chapa");
    extrusao(&mut d, [0., 0.], [l, w], esp, BoolOp::Add);
    d
}

fn por(a: &mut Assembly, dir: &Path, arq: &str, doc: &Document, pl: Placement) -> Id {
    std::fs::write(dir.join(arq), doc.to_json()).unwrap();
    let id = a.add_component(arq.trim_end_matches(".fkp"), NodeKind::Part { path: arq.into() }, pl, None);
    a.node_mut(id).unwrap().fixed = true;
    id
}

fn fileira(a: &Assembly, cache: &mut PartCache, dir: &Path, comp: Id, face: V3, aresta: V3, fam: &str, tam: &str) -> Fileira {
    let Some(NodeKind::Part { path }) = a.node(comp).map(|n| n.kind.clone()) else { panic!() };
    let lp = cache.get(&dir.join(path), true).unwrap();
    let f = publica().familia(fam).unwrap();
    Fileira::nova(comp, face, releitura::viva_da_face(lp, face).unwrap(), Guia::Arestas(vec![(aresta, releitura::viva_da_aresta(lp, aresta))]), f, f.tamanho(tam).unwrap())
}

const R: f64 = 500.;
const PELE: f64 = 1.6;
const REFORCO: f64 = 2.;
const H: f64 = 300.;
const MEIA: f64 = 200.;

/// Pele de 1,6 sobre reforço de 2,0, no mesmo cilindro, com duas linhas alternadas de rebite embutido
/// ao longo da borda reta y = 200.
fn caso_do_aceite(nome: &str) -> (PathBuf, Assembly, PartCache, [Id; 2], Id) {
    let dir = pasta(nome);
    let mut a = Assembly::new("Painel");
    let pele = por(&mut a, &dir, "pele.fkp", &painel(R, PELE, H, MEIA), Default::default());
    let reforco = por(&mut a, &dir, "reforco.fkp", &painel(R - PELE, REFORCO, H, MEIA), Default::default());
    let mut cache = PartCache::default();
    let mut f = fileira(&a, &mut cache, &dir, pele, [R, 0., H / 2.], [(R * R - MEIA * MEIA).sqrt(), MEIA, H / 2.], "an426", "AN426-4");
    f.distancia = "12".into();
    f.divisao = Divisao::Passo { passo: "20".into(), centrar: true };
    (f.folga_ini, f.folga_fim) = ("20".into(), "20".into());
    (f.linhas, f.entre_linhas, f.alternada) = ("2".into(), "16".into(), true);
    let id = a.add_fileira(f);
    let r = sincronizar(&mut a, &mut cache, Some(&dir), publica());
    assert!(r.erros.is_empty(), "{r:?}");
    (dir, a, cache, [pele, reforco], id)
}

fn furar(a: &mut Assembly, dir: &Path, cache: &mut PartCache) -> crate::furos::RelatorioFuros {
    let r = crate::furos::sincronizar(a, Some(dir), Some(&dir.join("painel.fka")), cache, None);
    assert!(r.erros.is_empty() && r.faltas.is_empty(), "{r:?}");
    r
}

/// Posições esperadas à mão no aceite: a distância é arco no cilindro de raio 500, então cada linha
/// está em θ = asen(200/500) − distância/500, e o eixo aponta para o centro.
fn esperado() -> Vec<(V3, V3)> {
    let borda = (MEIA / R).asin();
    let mut v = vec![];
    // linha 1: 300 − 20 − 20 = 260 úteis, 13 vãos de 20: 14 rebites de z = 20 a 280
    // linha 2: 12 + 16 = 28 da borda, meio passo adiante: 13 rebites de z = 30 a 270
    for (dist, z0, n) in [(12., 20., 14), (28., 30., 13)] {
        let t = borda - dist / R;
        v.extend((0..n).map(|i| ([R * t.cos(), R * t.sin(), z0 + 20. * i as f64], [-t.cos(), -t.sin(), 0.])));
    }
    v
}

fn confere(achados: &[(V3, V3)], esperado: &[(V3, V3)], tol: f64) {
    assert_eq!(achados.len(), esperado.len());
    for (p, d) in esperado {
        let perto = achados.iter().map(|(q, _)| norm(sub(*p, *q))).fold(f64::MAX, f64::min);
        assert!(achados.iter().any(|(q, e)| norm(sub(*p, *q)) < tol && norm(sub(*d, *e)) < 1e-6), "falta {p:?}: o mais perto está a {perto}");
    }
}

#[test]
fn aceite_painel_curvo_com_duas_linhas_alternadas() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (dir, mut a, mut cache, [pele, reforco], id) = caso_do_aceite("aceite");
    let f = a.fileira(id).unwrap().clone();
    assert!(f.avisos.is_empty(), "{:?}", f.avisos);
    confere(&f.eixos(&a).unwrap(), &esperado(), 1e-4);
    // pilha 1,6 + 2,0 = 3,6; L ≥ 3,6 + 1,5 × 3,175 = 8,3625: o primeiro da série é 9,525
    assert!(f.pontos.iter().all(|p| (p.pega() - 3.6).abs() < 1e-6 && p.comprimento == 9.525), "{:?}", f.pontos[0]);
    // furo no meio da faixa publicada: (3,175 + 3,277) / 2 = 3,226
    assert!(f.pontos.iter().all(|p| p.furo == 3.226 && p.cone == Some([5.715, 100.])));
    // cada componente tem a cabeça na face e o Z para fora
    let nos: Vec<(V3, V3)> = f.pecas.iter().map(|p| a.node(p.id).unwrap().placement).map(|p| (p.origin, p.rot[2].map(|x| -x))).collect();
    confere(&nos, &esperado(), 1e-4);

    // furos: um comando por peça, com todos os centros
    let s0: Vec<Shape> = ["pele.fkp", "reforco.fkp"].iter().map(|n| cache.get(&dir.join(n), true).unwrap().shape.clone().unwrap()).collect();
    let r = furar(&mut a, &dir, &mut cache);
    assert_eq!((r.gravados, r.pecas.len()), (2, 2), "{r:?}");
    let tab = |cache: &mut PartCache, n: &str| hole_table(&cache.get(&dir.join(n), true).unwrap().doc);
    let (tp, tr) = (tab(&mut cache, "pele.fkp"), tab(&mut cache, "reforco.fkp"));
    assert_eq!((tp.len(), tr.len()), (27, 27));
    assert!(tp.iter().all(|h| h.forma == FormaFuro::Escareado && h.diameter == 3.226 && h.d_boca == 5.715 && h.angulo == 100. && h.through), "{:?}", tp[0]);
    assert!(tr.iter().all(|h| h.forma == FormaFuro::Reto && h.diameter == 3.226 && h.through), "{:?}", tr[0]);
    confere(&tp.iter().map(|h| (h.pos, h.dir)).collect::<Vec<_>>(), &esperado(), 1e-4);
    // material tirado em volta de um rebite: reforço, um cilindro de 2,0; pele, um cilindro de 1,6 mais a
    // coroa do cone de 100°, de altura k = (5,715 − 3,226)/2/tan 50° = 1,0442. A medida é num miolo de
    // Ø10: na peça inteira o erro da integral do kernel (5 em 100 mil) passaria do volume dos furos
    let s1: Vec<Shape> = ["pele.fkp", "reforco.fkp"].iter().map(|n| cache.get(&dir.join(n), true).unwrap().shape.clone().unwrap()).collect();
    for (p, d) in [esperado()[0], esperado()[20]] {
        let miolo = Shape::hole_tool_ext(soma(p, d, -1.), d, 10., 6., fenkra_kernel::HoleShape::Simple, 0., 0.).unwrap();
        let tirou = |i: usize| s0[i].comum_medida(&miolo).unwrap().mass().volume - s1[i].comum_medida(&miolo).unwrap().mass().volume;
        let (rf, rk) = (3.226 / 2., 5.715 / 2.);
        let k = (rk - rf) / 50f64.to_radians().tan();
        let tira_r = PI * rf * rf * REFORCO;
        let tira_p = PI * rf * rf * (PELE - k) + PI * k / 3. * (rf * rf + rf * rk + rk * rk);
        assert!((tirou(1) / tira_r - 1.).abs() < 0.01, "reforço {} contra {tira_r}", tirou(1));
        assert!((tirou(0) / tira_p - 1.).abs() < 0.01, "pele {} contra {tira_p}", tirou(0));
    }

    // com os furos feitos, a pega é a mesma, e nada é refeito nem regravado
    crate::load::refresh_refs(&mut a, &mut cache, Some(&dir));
    crate::load::refresh_refs(&mut a, &mut cache, Some(&dir));
    assert!(a.fileira(id).unwrap().pontos.iter().all(|p| (p.pega() - 3.6).abs() < 1e-6));
    assert!(sincronizar(&mut a, &mut cache, Some(&dir), publica()).refeitas.is_empty());
    assert!(furar(&mut a, &dir, &mut cache).pecas.is_empty());

    // lista de peças
    let linhas = |a: &Assembly| crate::bom::bom(a, Some(&dir), crate::bom::BomLevel::Topo).into_iter().filter(|l| l.key.contains("fixadores/")).map(|l| (l.key.clone(), l.qty as usize)).collect::<Vec<_>>();
    assert_eq!(linhas(&a), vec![("fixadores/an426_AN426-4x9.525.fkp".to_string(), 27)]);

    // ---- troca por pino com colar
    let ids: Vec<Id> = f.pecas.iter().map(|p| p.id).collect();
    a.fileira_mut(id).unwrap().trocar_familia(publica(), "hl18");
    crate::load::refresh_refs(&mut a, &mut cache, Some(&dir));
    let g = a.fileira(id).unwrap().clone();
    assert_eq!(g.tamanho, "HL18PB5", "o diâmetro mais perto de 3,175 na família");
    assert_eq!(g.pecas.iter().map(|p| p.id).collect::<Vec<_>>(), ids, "os componentes são os mesmos");
    confere(&g.eixos(&a).unwrap(), &esperado(), 1e-4);
    // L ≥ 3,6 + 7,9375 = 11,5375: 12,7
    assert!(g.pontos.iter().all(|p| p.comprimento == 12.7 && p.furo == 4.1402 && p.cone.is_none()), "{:?}", g.pontos[0]);
    assert_eq!(linhas(&a), vec![("fixadores/hl18_HL18PB5x12.7.fkp".to_string(), 27)]);
    let r = furar(&mut a, &dir, &mut cache);
    assert_eq!((r.gravados, r.movidos, r.removidos), (0, 2, 0), "o mesmo comando muda de medida: {r:?}");
    for n in ["pele.fkp", "reforco.fkp"] {
        let t = tab(&mut cache, n);
        assert!(t.len() == 27 && t.iter().all(|h| h.forma == FormaFuro::Reto && h.diameter == 4.1402), "{n}: {:?}", t[0]);
    }
    assert!(g.avisos.iter().any(|x| x.texto.contains("sem faixa de furo")), "{:?}", g.avisos);

    // ---- apagar a fileira leva prendedores e furos
    a.delete(id);
    assert!(a.fileiras.is_empty() && a.features.is_empty());
    assert_eq!(a.nodes.iter().filter(|n| matches!(n.kind, NodeKind::Part { .. })).map(|n| n.id).collect::<Vec<_>>(), vec![pele, reforco]);
    let r = furar(&mut a, &dir, &mut cache);
    assert_eq!(r.removidos, 2);
    assert!(tab(&mut cache, "pele.fkp").is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pular_e_trocar_um_so() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (dir, mut a, mut cache, _, id) = caso_do_aceite("um_so");
    let f = a.fileira(id).unwrap().clone();
    let vizinho = f.pecas.iter().find(|p| (p.linha, p.pos) == (0, 5)).unwrap().id;
    // apagar um componente da fileira na árvore é pular aquela posição
    a.delete(f.pecas.iter().find(|p| (p.linha, p.pos) == (0, 4)).unwrap().id);
    assert_eq!(a.fileira(id).unwrap().excecao(0, 4), Some(&Acao::Pular));
    a.fileira_mut(id).unwrap().definir_excecao(1, 2, Some(Acao::Trocar { familia: "an470".into(), tamanho: "AN470-5".into() }));
    crate::load::refresh_refs(&mut a, &mut cache, Some(&dir));
    let g = a.fileira(id).unwrap().clone();
    assert_eq!((g.pontos.len(), g.pecas.len()), (26, 26));
    assert_eq!(g.pecas.iter().find(|p| (p.linha, p.pos) == (0, 5)).unwrap().id, vizinho, "os vizinhos não mudam de chave");
    let t = g.pontos.iter().find(|p| (p.linha, p.pos) == (1, 2)).unwrap();
    // 3,6 + 1,5 × 3,969 = 9,5535: passa de 9,525 e pega 11,112; furo (3,969 + 4,089)/2 = 4,029
    assert_eq!((t.comprimento, t.furo, t.cone), (11.112, 4.029, None));
    furar(&mut a, &dir, &mut cache);
    let tab = hole_table(&cache.get(&dir.join("pele.fkp"), true).unwrap().doc);
    assert_eq!(tab.len(), 26);
    assert_eq!(tab.iter().filter(|h| h.diameter == 4.029 && h.forma == FormaFuro::Reto).count(), 1);
    // tirar a exceção devolve o prendedor da fileira
    a.fileira_mut(id).unwrap().definir_excecao(0, 4, None);
    a.fileira_mut(id).unwrap().definir_excecao(1, 2, None);
    crate::load::refresh_refs(&mut a, &mut cache, Some(&dir));
    furar(&mut a, &dir, &mut cache);
    assert_eq!(hole_table(&cache.get(&dir.join("pele.fkp"), true).unwrap().doc).iter().filter(|h| h.diameter == 3.226).count(), 27);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn laco_no_tubo_nao_fura_a_parede_de_la() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // tubo de raio 50 e parede 2: 12 rebites a 10 mm da boca, em volta toda
    let dir = pasta("tubo");
    let mut a = Assembly::new("Tubo");
    let t = por(&mut a, &dir, "tubo.fkp", &tubo(50., 2., 80.), Default::default());
    let mut cache = PartCache::default();
    let face = [50. * 0.3f64.cos(), 50. * 0.3f64.sin(), 40.];
    let mut f = fileira(&a, &mut cache, &dir, t, face, [0., 50., 0.], "an470", "AN470-4");
    f.distancia = "10".into();
    f.divisao = Divisao::Quantidade { n: "12".into() };
    (f.folga_ini, f.folga_fim) = ("0".into(), "0".into());
    let id = a.add_fileira(f);
    crate::load::refresh_refs(&mut a, &mut cache, Some(&dir));
    let f = a.fileira(id).unwrap();
    assert!(f.avisos.is_empty(), "{:?}", f.avisos);
    // 360/12 = 30 graus entre vizinhos, todos em z = 10 e com o eixo para o centro
    let mut ang: Vec<f64> = f.pontos.iter().map(|p| {
        assert!((p.p[2] - 10.).abs() < 1e-5 && (p.p[0].hypot(p.p[1]) - 50.).abs() < 1e-6, "{:?}", p.p);
        assert!(norm(sub(p.dir, [-p.p[0] / 50., -p.p[1] / 50., 0.])) < 1e-6, "{:?}", p.dir);
        p.p[1].atan2(p.p[0]).to_degrees()
    }).collect();
    ang.sort_by(f64::total_cmp);
    assert!(ang.len() == 12 && ang.windows(2).all(|w| (w[1] - w[0] - 30.).abs() < 1e-3), "{ang:?}");
    let v0 = cache.get(&dir.join("tubo.fkp"), true).unwrap().shape.as_ref().unwrap().mass().volume;
    furar(&mut a, &dir, &mut cache);
    let lp = cache.get(&dir.join("tubo.fkp"), true).unwrap();
    let tira = v0 - lp.shape.as_ref().unwrap().mass().volume;
    let um = PI * (3.226f64 / 2.).powi(2) * 2.;
    // furar a parede de lá daria 24 furos
    assert!((tira / um - 12.).abs() < 0.12, "{} furos", tira / um);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn chapa_plana_com_parafuso_porca_e_cabeca_do_outro_lado() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dir = pasta("plana");
    let mut a = Assembly::new("Plana");
    let baixo = por(&mut a, &dir, "baixo.fkp", &chapa(200., 60., 5.), Default::default());
    let _cima = por(&mut a, &dir, "cima.fkp", &chapa(200., 60., 3.), Placement { origin: [0., 0., 5.], ..Default::default() });
    let mut cache = PartCache::default();
    // apoio e guia na face de baixo (z = 0) da peça de baixo, borda y = 0
    let mut f = fileira(&a, &mut cache, &dir, baixo, [100., 30., 0.], [100., 0., 0.], "iso4762", "M6");
    assert_eq!((f.superior.len(), f.inferior.len(), f.tem_na_pilha()), (1, 2, (true, true)), "nasce com a pilha do assistente");
    f.superior.clear();
    f.distancia = "15".into();
    f.divisao = Divisao::Quantidade { n: "5".into() };
    (f.folga_ini, f.folga_fim) = ("20".into(), "20".into());
    let id = a.add_fileira(f);
    crate::load::refresh_refs(&mut a, &mut cache, Some(&dir));
    let f = a.fileira(id).unwrap().clone();
    let mut xs: Vec<f64> = f.pontos.iter().map(|p| p.p[0]).collect();
    xs.sort_by(f64::total_cmp);
    // 200 − 40 = 160 em 4 vãos de 40
    for (x, quer) in xs.iter().zip([20., 60., 100., 140., 180.]) {
        assert!((x - quer).abs() < 1e-6, "{xs:?}");
    }
    assert!(f.pontos.iter().all(|p| (p.p[1] - 15.).abs() < 1e-6 && p.p[2].abs() < 1e-9 && norm(sub(p.dir, [0., 0., 1.])) < 1e-9));
    // parafuso, arruela e porca: 8 + 1,6 (ISO 7089 M6) + 5,2 (ISO 4032 M6) + 2 passos de 1 = 16,8: L 20
    assert!(f.pontos.iter().all(|p| p.comprimento == 20.), "{:?}", f.pontos[0].comprimento);
    assert_eq!(f.pecas.len(), 15);
    let z = |f: &Fileira, item: u8| a.node(f.pecas.iter().find(|p| p.item == item).unwrap().id).unwrap().placement.origin[2];
    assert!((z(&f, 0)).abs() < 1e-9 && (z(&f, 1) - 8.).abs() < 1e-6 && (z(&f, 2) - 9.6).abs() < 1e-6, "{} {} {}", z(&f, 0), z(&f, 1), z(&f, 2));
    // cabeça do outro lado: apoio em z = 8, ponta para baixo
    a.fileira_mut(id).unwrap().cabeca_oposta = true;
    crate::load::refresh_refs(&mut a, &mut cache, Some(&dir));
    let g = a.fileira(id).unwrap();
    assert!(g.pontos.iter().all(|p| (p.p[2] - 8.).abs() < 1e-6 && norm(sub(p.dir, [0., 0., -1.])) < 1e-9 && p.trechos[0].comp != baixo), "{:?}", g.pontos[0]);
    furar(&mut a, &dir, &mut cache);
    for n in ["baixo.fkp", "cima.fkp"] {
        let t = hole_table(&cache.get(&dir.join(n), true).unwrap().doc);
        assert!(t.len() == 5 && t.iter().all(|h| h.diameter == 6.6), "{n}");
    }
    // os furos da fileira já têm dono: preencher furos não põe outro parafuso neles
    let r = crate::fixadores::preencher_furos(&mut a, Some(&dir), &mut cache, &OpcoesFixadores::default()).unwrap();
    assert_eq!((r.fixadores, r.pulados, a.pilhas.len()), (0, 5, 0), "{:?}", r.avisos);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn avisa_sem_mudar_nada() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dir = pasta("avisos");
    let mut a = Assembly::new("Avisos");
    let c = por(&mut a, &dir, "chapa.fkp", &chapa(100., 40., 0.8), Default::default());
    let mut cache = PartCache::default();
    let mut f = fileira(&a, &mut cache, &dir, c, [50., 20., 0.8], [50., 0., 0.8], "an426", "AN426-4");
    f.distancia = "5".into();
    f.divisao = Divisao::Passo { passo: "8".into(), centrar: false };
    (f.folga_ini, f.folga_fim) = ("10".into(), "10".into());
    let id = a.add_fileira(f);
    crate::load::refresh_refs(&mut a, &mut cache, Some(&dir));
    let f = a.fileira(id).unwrap().clone();
    // 80 úteis em 10 vãos de 8: 11 rebites, todos no lugar apesar dos avisos
    assert_eq!(f.pontos.len(), 11);
    let tem = |t: &str| f.avisos.iter().any(|x| !x.erro && x.pontos.len() == 11 && x.texto.contains(t));
    // borda 5 < 2,5 × 3,175 = 7,94; passo 8 < 3 × 3,175 = 9,53 (9,525); cone de 1,04 numa chapa de 0,8
    assert!(tem("5 mm da borda; a regra prática pede 7.94"), "{:?}", f.avisos);
    assert!(tem("passo de 8 mm; a regra prática pede 9.5"), "{:?}", f.avisos);
    assert!(tem("cone de 1.04 mm atravessa a chapa da cabeça, de 0.8 mm"), "{:?}", f.avisos);
    // os limites são da pessoa
    let g = a.fileira_mut(id).unwrap();
    (g.min_borda, g.min_passo) = (Some(1.5), 2.);
    crate::load::refresh_refs(&mut a, &mut cache, Some(&dir));
    assert_eq!(a.fileira(id).unwrap().avisos.len(), 1);
    // regra impossível: erro escrito, prendedores onde estavam
    a.fileira_mut(id).unwrap().folga_ini = "95".into();
    crate::load::refresh_refs(&mut a, &mut cache, Some(&dir));
    let g = a.fileira(id).unwrap();
    assert!(g.avisos[0].erro && g.avisos[0].texto.contains("comprimento da guia"), "{:?}", g.avisos);
    assert_eq!(g.pecas.len(), 11);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn acompanha_a_peca_e_a_forma_dela() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (dir, mut a, mut cache, [pele, reforco], id) = caso_do_aceite("segue");
    furar(&mut a, &dir, &mut cache);
    let antes = std::fs::read_to_string(dir.join("pele.fkp")).unwrap();
    // o conjunto inteiro gira 90 graus em Z e sobe 100: os prendedores vão junto na solução
    let pl = Placement { origin: [0., 0., 100.], rot: [[0., 1., 0.], [-1., 0., 0.], [0., 0., 1.]] };
    for c in [pele, reforco] {
        a.node_mut(c).unwrap().placement = pl;
    }
    crate::solve::solve(&mut a);
    let quer: Vec<(V3, V3)> = esperado().into_iter().map(|(p, d)| (pl.point(p), pl.dir(d))).collect();
    let f = a.fileira(id).unwrap();
    confere(&f.pecas.iter().map(|p| a.node(p.id).unwrap().placement).map(|p| (p.origin, p.rot[2].map(|x| -x))).collect::<Vec<_>>(), &quer, 1e-4);
    crate::load::refresh_refs(&mut a, &mut cache, Some(&dir));
    assert!(furar(&mut a, &dir, &mut cache).pecas.is_empty(), "mover tudo junto não regrava as peças");
    assert_eq!(std::fs::read_to_string(dir.join("pele.fkp")).unwrap(), antes);

    // o reforço engrossa de 2 para 5: pega 6,6, L ≥ 11,3625: 12,7
    std::fs::write(dir.join("reforco.fkp"), painel(R - PELE, 5., H, MEIA).to_json()).unwrap();
    cache.forget(&dir.join("reforco.fkp"));
    crate::load::refresh_refs(&mut a, &mut cache, Some(&dir));
    let f = a.fileira(id).unwrap();
    assert!(f.pontos.iter().all(|p| (p.pega() - 6.6).abs() < 1e-6 && p.comprimento == 12.7), "{:?}", f.pontos[0]);

    // sem o reforço sobra a pele: pega 1,6, L ≥ 6,3625: 7,938
    a.delete(reforco);
    crate::load::refresh_refs(&mut a, &mut cache, Some(&dir));
    let f = a.fileira(id).unwrap();
    assert!(f.pontos.iter().all(|p| (p.pega() - 1.6).abs() < 1e-6 && p.comprimento == 7.938), "{:?}", f.pontos[0]);
    // apagar a peça da face leva a fileira
    a.delete(pele);
    assert!(a.fileiras.is_empty() && a.nodes.iter().all(|n| matches!(n.kind, NodeKind::Group)));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn painel_aberto_nao_grava_e_isolar_tira_a_peca() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (dir, mut a, mut cache, [pele, _], id) = caso_do_aceite("aberto");
    furar(&mut a, &dir, &mut cache);
    let antes = std::fs::read_to_string(dir.join("pele.fkp")).unwrap();
    a.fileira_mut(id).unwrap().em_edicao = true;
    a.fileira_mut(id).unwrap().distancia = "14".into();
    crate::load::refresh_refs(&mut a, &mut cache, Some(&dir));
    assert!(furar(&mut a, &dir, &mut cache).pecas.is_empty());
    assert_eq!(std::fs::read_to_string(dir.join("pele.fkp")).unwrap(), antes, "o arquivo só muda ao concluir");
    a.fileira_mut(id).unwrap().em_edicao = false;
    crate::load::refresh_refs(&mut a, &mut cache, Some(&dir));
    assert_eq!(furar(&mut a, &dir, &mut cache).movidos, 2);
    // a pessoa isola o furo na pele: a fileira não fura mais essa peça
    let full = dir.join("pele.fkp");
    let mut doc = cache.get(&full, false).unwrap().doc.clone();
    let ext = doc.external[0].id;
    doc.isolate_link(ext);
    crate::links::gravar_peca(&full, &doc, &mut cache).unwrap();
    furar(&mut a, &dir, &mut cache);
    crate::load::refresh_refs(&mut a, &mut cache, Some(&dir));
    furar(&mut a, &dir, &mut cache);
    assert_eq!(a.fileira(id).unwrap().sem_furo, vec![pele]);
    assert_eq!(cache.get(&full, false).unwrap().doc.features.iter().filter(|f| matches!(f.kind, FeatureKind::Hole(_))).count(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn arquivo_antigo_abre_igual_e_o_novo_volta_inteiro() {
    let mut a = Assembly::new("Antiga");
    a.add_component("Base", NodeKind::Part { path: "b.fkp".into() }, Placement::default(), None);
    let j = a.to_json();
    assert!(!j.contains("fileiras"), "sem fileira o arquivo não ganha campo");
    assert_eq!(Assembly::from_json(&j).unwrap(), a);
    // furo comum também não ganha campo
    assert!(!serde_json::to_string(&fenkra_core::HoleExtra::default()).unwrap().contains("dirs"));
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (dir, mut a, mut cache, _, id) = caso_do_aceite("json");
    let b = Assembly::from_json(&a.to_json()).unwrap();
    assert_eq!(a, b);
    // extrair a pele leva a fileira inteira, e desfazer devolve
    let pele = a.fileira(id).unwrap().comp;
    let (sub, no, rel) = a.extract_subassembly(&[pele], "Painel rebitado", "sub.fka");
    assert_eq!(rel.componentes, 29);
    assert!(a.fileiras.is_empty() && sub.fileiras.len() == 1 && sub.features.len() == 1 && sub.features[0].targets.len() == 2);
    a.inserir_de_volta(no, &sub).unwrap();
    assert_eq!((a.fileiras.len(), a.features.len()), (1, 1));
    crate::load::refresh_refs(&mut a, &mut cache, Some(&dir));
    assert!(a.fileiras[0].avisos.is_empty(), "{:?}", a.fileiras[0].avisos);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 500 rebites em duas linhas num painel curvo de 2,6 m. Mede e imprime; os limites são folgados
/// (computador ocupado, compilação de teste) e só pegam uma volta ao custo quadrático.
#[test]
fn quinhentos_prendedores_leves() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    use std::time::Instant;
    let dir = pasta("quinhentos");
    let mut a = Assembly::new("Painel");
    let pele = por(&mut a, &dir, "pele.fkp", &painel(R, 1.2, 2600., MEIA), Default::default());
    por(&mut a, &dir, "reforco.fkp", &painel(R - 1.2, 1.6, 2600., MEIA), Default::default());
    let mut cache = PartCache::default();
    // nesta peça a malha passa a mais de 0,5 mm da face: o apoio sai pela aresta, como no clique só nela
    let aresta = [(R * R - MEIA * MEIA).sqrt(), MEIA, 1300.];
    let lp = cache.get(&dir.join("pele.fkp"), true).unwrap();
    let (face, viva) = releitura::face_maior_da_aresta(lp, aresta).unwrap();
    assert!((face[0].hypot(face[1]) - R).abs() < 1e-6, "{face:?}");
    let fam = publica().familia("an426").unwrap();
    let mut f = Fileira::nova(pele, face, viva, Guia::Arestas(vec![(aresta, releitura::viva_da_aresta(lp, aresta))]), fam, fam.tamanho("AN426-3").unwrap());
    f.divisao = Divisao::Quantidade { n: "250".into() };
    (f.linhas, f.entre_linhas) = ("2".into(), "12".into());
    let id = a.add_fileira(f);
    let t = Instant::now();
    crate::load::refresh_refs(&mut a, &mut cache, Some(&dir));
    let calculo = t.elapsed();
    let f = a.fileira(id).unwrap();
    assert_eq!(f.pecas.len(), 500, "{:?}", f.avisos);
    assert!(a.nodes.iter().filter(|n| f.pecas.iter().any(|p| p.id == n.id)).all(|n| n.simplificada));
    assert_eq!(std::fs::read_dir(dir.join("fixadores")).unwrap().count(), 1, "um arquivo para os 500");
    let t = Instant::now();
    crate::load::refresh_refs(&mut a, &mut cache, Some(&dir));
    let parado = t.elapsed();
    let t = Instant::now();
    crate::solve::solve(&mut a);
    let solucao = t.elapsed();
    let t = Instant::now();
    let c = crate::view::compor(&a, Some(&dir), &mut cache, &mut vec![], None).unwrap();
    let vista = t.elapsed();
    let mut formas: Vec<*const crate::lod::Prototipo> = c.instancias.iter().map(|i| std::sync::Arc::as_ptr(&i.prototipo)).collect();
    formas.sort();
    formas.dedup();
    assert_eq!((c.instancias.len(), formas.len()), (502, 3), "500 rebites numa malha só");
    let t = Instant::now();
    furar(&mut a, &dir, &mut cache);
    let gravar = t.elapsed();
    let t = Instant::now();
    let faces = cache.get(&dir.join("pele.fkp"), true).unwrap().shape.as_ref().unwrap().face_count();
    let furos = t.elapsed();
    // seis faces da chapa e, em cada furo, o cilindro e o cone
    assert_eq!(faces, 6 + 2 * 500);
    let json = a.to_json().len() / 1024;
    println!("500 rebites: cálculo {calculo:?}, sem mudança {parado:?}, solução {solucao:?}, vista {vista:?}, gravar furos {gravar:?}, peça com 500 furos {furos:?}, arquivo {json} KiB");
    assert!(parado.as_millis() < 2000 && solucao.as_millis() < 2000, "sem mudança {parado:?}, solução {solucao:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn guia_por_arco_e_cadeia() {
    // semicírculo de raio 100 amostrado a cada 5 graus: comprimento π·100 e pontos no arco
    let p: Vec<V3> = (0..=36).map(|i| (i as f64 * 5.).to_radians()).map(|t| [100. * t.cos(), 100. * t.sin(), 0.]).collect();
    let c = Curva::nova(p.clone()).unwrap();
    assert!((c.total - 100. * PI).abs() < 1e-3, "{}", c.total);
    let (q, t) = c.em(100. * PI / 3.);
    assert!(norm(sub(q, [50., 86.60254037844387, 0.])) < 1e-3 && norm(sub(t, [-0.8660254037844387, 0.5, 0.])) < 1e-4, "{q:?} {t:?}");
    // reta que chega ao começo do arco, fora de ordem e ao contrário: 40 + π·100
    let junto = encadear(vec![p, vec![[100., 0., 0.], [100., -40., 0.]]]).unwrap();
    let c = Curva::nova(junto).unwrap();
    assert!((c.total - 40. - 100. * PI).abs() < 0.02, "{}", c.total);
    assert!(encadear(vec![vec![[0.; 3], [1., 0., 0.]], vec![[5., 0., 0.], [6., 0., 0.]]]).is_err());
}
