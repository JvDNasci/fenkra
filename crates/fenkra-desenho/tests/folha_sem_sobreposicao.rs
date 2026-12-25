// SPDX-License-Identifier: LGPL-2.1-or-later
//! B614: tabela, vista com cotas e balões, legenda e símbolo de projeção reservam área e nunca se
//! cruzam, em A4, A3 e A1; a escala pedida não muda; sem lugar, a folha cresce ou continua.
//! Com `FENKRA_EXEMPLOS_SAIDA`, grava um PDF por caso.

use fenkra_core::sketch::Curve;
use fenkra_core::*;
use fenkra_desenho::arranjo::{self, Tipo};
use fenkra_desenho::detalhar::{conferir, detalhar, Detalhado, Pedido, Vista};
use fenkra_desenho::layout::{sheet, Item, Prim};
use fenkra_desenho::source::Models;
use fenkra_desenho::*;

fn esboco(d: &mut Document, plano: OriginPlane, pts: &[[f64; 2]], furos: &[[f64; 3]]) -> Id {
    let mut data = SketchData::default();
    let mut n = 14_000_000u64;
    let mut al = move || {
        n += 1;
        Id(n)
    };
    let ids: Vec<Id> = pts.iter().map(|p| data.add_point(&mut al, p[0], p[1])).collect();
    for i in 0..ids.len() {
        data.add_curve(&mut al, Curve::Line { a: ids[i], b: ids[(i + 1) % ids.len()] }, false);
    }
    for f in furos {
        let c = data.add_point(&mut al, f[0], f[1]);
        data.add_curve(&mut al, Curve::Circle { c, r: f[2] }, false);
    }
    d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(plano), data }))
}

fn prisma(plano: OriginPlane, pts: &[[f64; 2]], furos: &[[f64; 3]], altura: &str) -> Document {
    let mut d = Document::new("Peça");
    let sk = esboco(&mut d, plano, pts, furos);
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind(altura.into()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
    d
}

/// Placa com 32 furos (recurso de furo, que alimenta a tabela de furos).
fn placa_furada() -> Document {
    let mut d = prisma(OriginPlane::XY, &[[0., 0.], [250., 0.], [250., 130.], [0., 130.]], &[], "10");
    let mut data = SketchData::default();
    let mut n = 15_000_000u64;
    let mut al = move || {
        n += 1;
        Id(n)
    };
    for i in 0..8 {
        for j in 0..4 {
            let p = data.add_point(&mut al, 20. + 30. * i as f64, 20. + 30. * j as f64);
            data.add_curve(&mut al, Curve::Point { p }, false);
        }
    }
    let sketch = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
    d.add_feature(FeatureKind::Hole(Hole { sketch, kind: HoleKind::Simples, diameter: "8".into(), depth: Extent::ThroughAll, thread: None, thread_modeled: false, standard: None, points: vec![], dir: None, reverse: true, tip: None, taper: "0".into(), left_hand: false, extra: Default::default() }));
    d
}

fn comprida() -> Document {
    prisma(OriginPlane::XY, &[[0., 0.], [3000., 0.], [3000., 40.], [0., 40.]], &[], "40")
}

fn cunha() -> Document {
    prisma(OriginPlane::XZ, &[[0., 0.], [80., 0.], [80., 20.], [40., 50.]], &[], "40")
}

fn chapa() -> Document {
    let s = |x: &str| x.to_string();
    let mut d = Document::new("Chapa");
    d.sheet = Some(SheetParams { thickness: s("2"), radius: s("2"), k: s("0.44"), flat: false, ..Default::default() });
    let sk = esboco(&mut d, OriginPlane::XY, &[[0., 0.], [100., 0.], [100., 50.], [0., 50.]], &[[30., 25., 5.], [70., 25., 5.]]);
    d.add_feature(FeatureKind::SmWall(SmWall { sketch: sk, reverse: false, offset: String::new(), mid: false, surface: None }));
    for y in [0., 50.] {
        d.add_feature(FeatureKind::SmFlange(SmFlange { edge: [50., y, 2.], length: s("25"), angle: s("90"), radius: None, off1: s("0"), off2: s("0"), flip: false, relief: None, relief_kind: 0, side: 0, miter: false, min_gap: true, edge_key: None }));
    }
    d
}

/// Coluna com chapa de topo soldada e barras de comprimentos diferentes: lista de corte comprida.
fn soldado() -> Document {
    let s = |x: &str| x.to_string();
    let mut d = Document::new("Conjunto");
    let mut barras = vec![([0., 0., 0.], [0., 0., 80.])];
    barras.extend((0..16).map(|i| ([100., 60. * i as f64, 0.], [400. + 25. * i as f64, 60. * i as f64, 0.])));
    for (a, b) in barras {
        let caminho = CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(a), b: PointRef::Fixed(b), start: s("0"), end: s("0") }));
        d.add_feature(FeatureKind::StructMember(StructMember {
            paths: vec![caminho],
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
            corner: CornerMode::MeiaEsquadria,
            gap: s("0"),
            joints: vec![],
            material: String::new(),
            mirror: false,
            tube_bend: None,
            fit: Default::default(),
        }));
    }
    d.add_feature(FeatureKind::StructPlate(StructPlate::nova([0., 0., 80.], "8", "15")));
    let mut w = StructWeld::novo("5");
    for p in [[20., 0., 40.], [-20., 0., 40.], [0., 20., 40.], [0., -20., 40.]] {
        w.adicionar(p, None);
    }
    w.picking_b = true;
    w.adicionar([22., 0., 80.], None);
    w.picking_b = false;
    d.add_feature(FeatureKind::StructWeld(w));
    d
}

fn gerar(nome: &str, doc: &Document, mut p: Pedido) -> (Detalhado, Models) {
    let pasta = std::env::temp_dir().join(format!("fenkra_folha_{nome}_{}", std::process::id()));
    std::fs::create_dir_all(&pasta).unwrap();
    std::fs::write(pasta.join("p.fkp"), doc.to_json()).unwrap();
    let src = Source { path: "p.fkp".into(), display_state: String::new(), hidden: vec![] };
    let mut m = Models::new(Some(pasta));
    p.nome = nome.into();
    p.norma = TitleStyle::Iso7200;
    let det = detalhar(&src, &mut m, &p).unwrap();
    (det, m)
}

fn cruzam(a: ([f64; 2], [f64; 2]), b: ([f64; 2], [f64; 2])) -> bool {
    let lado = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    lado(a.0, a.1, b.0) * lado(a.0, a.1, b.1) < 0. && lado(b.0, b.1, a.0) * lado(b.0, b.1, a.1) < 0.
}

/// A haste da seta da auxiliar (9 mm, com a vista auxiliar como dona) não cruza nenhuma cota.
fn seta_limpa(nome: &str, d: &Drawing, m: &mut Models) -> Vec<String> {
    let mut erros = vec![];
    for filha in d.views.iter().filter(|v| v.aux.is_some()) {
        let mae = d.view(filha.aux.as_ref().unwrap().mae).unwrap();
        let itens: Vec<Item> = sheet(d, mae.sheet, m);
        let segs = |it: &Item| match &it.prim {
            Prim::Line { pts, .. } => pts.windows(2).map(|w| (w[0], w[1])).collect(),
            _ => vec![],
        };
        let hastes: Vec<_> = itens.iter().filter(|it| it.owner == Some(filha.id)).flat_map(segs).filter(|(a, b)| ((a[0] - b[0]).hypot(a[1] - b[1]) - 9.).abs() < 1e-6).collect();
        if hastes.is_empty() {
            erros.push(format!("{nome}: seta da auxiliar não encontrada"));
        }
        let cotas: Vec<_> = itens.iter().filter(|it| d.dims.iter().any(|x| it.owner == Some(x.id))).flat_map(segs).collect();
        if hastes.iter().any(|h| cotas.iter().any(|c| cruzam(*h, *c))) {
            erros.push(format!("{nome}: a seta da auxiliar cruza uma cota"));
        }
    }
    erros
}

/// Chamadas de balão: não se cruzam, não atravessam outro balão nem texto.
fn chamadas_limpas(nome: &str, d: &Drawing, m: &mut Models) -> Vec<String> {
    const R: f64 = 5.6;
    let mut erros = vec![];
    for folha in &d.sheets {
        let baloes: Vec<&Note> = d.notes.iter().filter(|n| n.sheet == folha.id && n.kind == NoteKind::Balloon).collect();
        if baloes.is_empty() {
            continue;
        }
        let textos: Vec<(f64, f64, f64, f64, String, Option<Id>)> = sheet(d, folha.id, m)
            .iter()
            .filter_map(|it| match &it.prim {
                Prim::Text { text, .. } if !text.trim().is_empty() => {
                    let q = fenkra_desenho::geometria::pontos(it);
                    let f = |k: usize, max: bool| q.iter().map(|p| p[k]).fold(if max { f64::MIN } else { f64::MAX }, if max { f64::max } else { f64::min });
                    Some((f(0, false), f(1, false), f(0, true), f(1, true), text.clone(), it.owner))
                }
                _ => None,
            })
            .collect();
        let chamada = |n: &Note| {
            let t = n.leader.unwrap();
            let u = [t[0] - n.pos[0], t[1] - n.pos[1]];
            let l = u[0].hypot(u[1]).max(1e-9);
            ([n.pos[0] + u[0] / l * R, n.pos[1] + u[1] / l * R], t)
        };
        for (i, a) in baloes.iter().enumerate() {
            let s = chamada(a);
            for b in &baloes[i + 1..] {
                if cruzam(s, chamada(b)) {
                    erros.push(format!("{nome}: chamadas {} e {} se cruzam", a.text, b.text));
                }
            }
            // pontos ao longo da chamada
            let pontos: Vec<[f64; 2]> = (0..=200).map(|k| [s.0[0] + (s.1[0] - s.0[0]) * k as f64 / 200., s.0[1] + (s.1[1] - s.0[1]) * k as f64 / 200.]).collect();
            for b in baloes.iter().filter(|b| b.id != a.id) {
                if pontos.iter().any(|p| (p[0] - b.pos[0]).hypot(p[1] - b.pos[1]) < R) {
                    erros.push(format!("{nome}: a chamada {} atravessa o balão {}", a.text, b.text));
                }
            }
            for x in textos.iter().filter(|x| x.5 != Some(a.id)) {
                if pontos.iter().any(|p| p[0] > x.0 && p[0] < x.2 && p[1] > x.1 && p[1] < x.3) {
                    erros.push(format!("{nome}: a chamada {} atravessa o texto {}", a.text, x.4));
                }
            }
        }
    }
    erros
}

fn medir(nome: &str, det: &Detalhado, m: &mut Models) -> Vec<String> {
    let d = &det.desenho;
    let mut erros = vec![];
    let blocos = arranjo::blocos(d, m);
    let nome_de = |b: &arranjo::Bloco| {
        let n = b.dono.and_then(|i| d.view(i).map(|v| v.name.clone()).or_else(|| d.tables.iter().find(|t| t.id == i).map(|t| t.kind.label().to_string())));
        format!("{:?} {} [{:.0},{:.0}..{:.0},{:.0}]", b.tipo, n.unwrap_or_default(), b.lo[0], b.lo[1], b.hi[0], b.hi[1])
    };
    for (i, a) in blocos.iter().enumerate() {
        erros.extend(blocos[i + 1..].iter().filter(|b| a.cruza(b)).map(|b| format!("{nome}: {} cruza {}", nome_de(a), nome_de(b))));
        let [w, h] = d.sheet(a.folha).unwrap().size();
        if a.tipo != Tipo::Legenda && (a.lo[0] < 20. || a.lo[1] < 10. || a.hi[0] > w - 10. || a.hi[1] > h - 10.) {
            erros.push(format!("{nome}: {} passa da moldura", nome_de(a)));
        }
    }
    assert_eq!(blocos.iter().filter(|b| b.tipo == Tipo::Vista).count(), d.views.len(), "{nome}: vista sem bloco");
    let c = conferir(d, m);
    if !c.sobrepostos.is_empty() || c.fora > 0 {
        erros.push(format!("{nome}: texto sobreposto {:?}, fora {}", c.sobrepostos, c.fora));
    }
    erros.extend(seta_limpa(nome, d, m));
    let baloes: Vec<_> = d.notes.iter().filter(|n| n.kind == NoteKind::Balloon).collect();
    for (i, a) in baloes.iter().enumerate() {
        erros.extend(baloes[i + 1..].iter().filter(|b| a.sheet == b.sheet && (a.pos[0] - b.pos[0]).hypot(a.pos[1] - b.pos[1]) < 12.).map(|b| format!("{nome}: balão {} em cima do {}", a.text, b.text)));
    }
    erros.extend(chamadas_limpas(nome, d, m));
    if let Some(destino) = std::env::var_os("FENKRA_EXEMPLOS_SAIDA") {
        let f = std::path::Path::new(&destino).join(format!("{nome}.pdf"));
        export::save(d, d.sheets[0].id, m, f.to_str().unwrap()).unwrap();
    }
    erros
}

fn caso(nome: &str, doc: &Document, base: Pedido) {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut erros = vec![];
    for f in [Format::A4, Format::A3, Format::A1] {
        let nome = format!("{nome}_{}", f.label());
        let (det, mut m) = gerar(&nome, doc, Pedido { formato: Some(f), ..base.clone() });
        println!("{nome}: {} {} folhas={} {:?}", det.formato.label(), scale_text(det.escala), det.desenho.sheets.len(), det.avisos);
        erros.extend(medir(&nome, &det, &mut m));
    }
    assert!(erros.is_empty(), "{}", erros.join("\n"));
}

fn pedido(vistas: &[Vista]) -> Pedido {
    Pedido { vistas: vistas.to_vec(), cotas: true, ..Default::default() }
}

#[test]
fn placa_com_muitos_furos() {
    caso("placa", &placa_furada(), pedido(&[Vista::Frente, Vista::Superior]));
}

#[test]
fn conjunto_soldado_com_lista_de_corte_longa() {
    let p = Pedido { tabelas: vec![TableKind::CutList, TableKind::Welds], baloes: true, solda: true, ..pedido(&[Vista::Frente, Vista::Superior, Vista::Isometrica]) };
    caso("soldado", &soldado(), p);
}

#[test]
fn chapa_planificada() {
    let p = Pedido { tabelas: vec![TableKind::Bends], ..pedido(&[Vista::Frente, Vista::Superior, Vista::Planificada]) };
    caso("chapa", &chapa(), p);
}

#[test]
fn peca_comprida_interrompida() {
    let p = Pedido { interromper: true, cotas_em: Some(fenkra_desenho::lote::Modo::Cadeia), ..pedido(&[Vista::Frente, Vista::Superior]) };
    caso("comprida", &comprida(), p);
}

#[test]
fn vista_auxiliar() {
    caso("auxiliar", &cunha(), pedido(&[Vista::Frente, Vista::Superior, Vista::Auxiliar]));
}

/// Formato e escala pedidos ficam como estão; o que não cabe vai para folhas de continuação.
#[test]
fn formato_e_escala_pedidos_nao_mudam_e_abre_continuacao() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let p = pedido(&[Vista::Frente, Vista::Superior, Vista::Lateral]);
    let (det, mut m) = gerar("placa_1x", &placa_furada(), Pedido { formato: Some(Format::A3), escala: Some(1.), ..p });
    println!("placa_1x: {} {} folhas={} {:?}", det.formato.label(), scale_text(det.escala), det.desenho.sheets.len(), det.avisos);
    assert_eq!((det.formato, det.escala), (Format::A3, 1.));
    assert!(det.desenho.sheets.iter().all(|s| s.format == Format::A3));
    assert!(det.desenho.views.iter().all(|v| v.scale == 1.));
    assert!(det.desenho.sheets.len() > 1, "{:?}", det.avisos);
    assert!(det.avisos.iter().any(|a| a.contains("continuação")), "{:?}", det.avisos);
    assert!(det.desenho.tables.iter().any(|t| t.kind == TableKind::Holes));
    let erros = medir("placa_continuacao", &det, &mut m);
    assert!(erros.is_empty(), "{}", erros.join("\n"));
}

/// A legenda pronta de cada norma sai sem rótulo nem valor encostado em linha.
#[test]
fn rotulos_do_carimbo_nao_tocam_linha() {
    for norma in [TitleStyle::Iso7200, TitleStyle::Abnt, TitleStyle::Ansi, TitleStyle::Simples] {
        let mut d = Drawing::new("Conjunto de referência", Format::A3);
        d.title.style = norma;
        let c = conferir(&d, &mut Models::new(None));
        assert!(c.sobrepostos.is_empty(), "{norma:?}: {:?}", c.sobrepostos);
    }
}

/// Ocupação e escala do soldado em A3. Antes (1:10, iso na mesma escala): cerca de 0,49 da moldura,
/// medido no PNG. A escala não pode cair e a isométrica fica no máximo uma escala abaixo.
#[test]
fn soldado_a3_ocupa_melhor_a_folha() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let p = Pedido { tabelas: vec![TableKind::CutList, TableKind::Welds], baloes: true, solda: true, ..pedido(&[Vista::Frente, Vista::Superior, Vista::Isometrica]) };
    let (det, mut m) = gerar("soldado_ocupacao", &soldado(), Pedido { formato: Some(Format::A3), ..p });
    let ocupado = arranjo::ocupacao_util(&det.desenho, &mut m);
    let escalas: Vec<(String, f64)> = det.desenho.views.iter().map(|v| (v.name.clone(), v.scale)).collect();
    println!("soldado_ocupacao: {} folhas={} ocupacao={ocupado:.2} {escalas:?}", scale_text(det.escala), det.desenho.sheets.len());
    assert!(det.escala >= 0.1 && det.desenho.sheets.len() == 1, "{:?}", det.avisos);
    assert!(det.desenho.views.iter().all(|v| v.scale == det.escala || (v.scale < det.escala && v.scale >= det.escala / 2.5)), "{escalas:?}");
    assert!(ocupado > 0.45, "{ocupado}");
    let erros = medir("soldado_ocupacao", &det, &mut m);
    assert!(erros.is_empty(), "{}", erros.join("\n"));
}
