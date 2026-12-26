// SPDX-License-Identifier: LGPL-2.1-or-later
//! B608: depois de concluir, aplicar ou cancelar um comando, a peça volta ao aspecto normal. O caso
//! da pessoa: chanfro, Concluir, e o chanfro ficava aceso até a operação seguinte. O mouse fica onde
//! clicou (ali a árvore reaparece) e nenhum quadro extra com movimento é dado.

use super::desselecionar_testes::Cena;
use super::*;
use crate::pmi_nota_cmd::tests::SERIE;
use fenkra_core::{EdgeExtra, EdgeMode, EdgeOp, Extent, Extrude, PointRef, RefKind};

fn s(x: &str) -> String {
    x.to_string()
}

fn bloco() -> (Document, Id) {
    let mut d = Document::new("bloco");
    let mut dados = fenkra_core::SketchData::default();
    let mut al = || d.alloc();
    dados.add_rect(&mut al, [-20., -15.], [20., 15.], false);
    let sk = d.add_feature(FeatureKind::Sketch(fenkra_core::Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data: dados }));
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: fenkra_core::BoolOp::Add, extent: Extent::Blind(s("20")), reverse: false, taper: s("0"), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
    (d, sk)
}

/// Um comando de cada família, sobre o documento que ele precisa.
fn caso(familia: &str) -> (Document, FeatureKind) {
    let (mut d, sk) = bloco();
    let aresta = EdgeOp { value: s("3"), edges: EdgeSel::Edges(vec![[0., -15., 20.]]), mode: EdgeMode::Constant, prop: Default::default(), keys: vec![], extra: EdgeExtra::default() };
    let k = match familia {
        "chanfro" => FeatureKind::Chamfer(aresta),
        "filete" => FeatureKind::Fillet(aresta),
        "chapa" => {
            let mut c = Document::new("chapa");
            // sem a chapa definida a parede dá erro e o Concluir mantém o painel aberto (B568)
            c.sheet = Some(fenkra_core::SheetParams::default());
            let mut dados = fenkra_core::SketchData::default();
            let mut al = || c.alloc();
            dados.add_rect(&mut al, [-40., -30.], [40., 30.], false);
            let sk = c.add_feature(FeatureKind::Sketch(fenkra_core::Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data: dados }));
            return (c, FeatureKind::SmWall(fenkra_core::SmWall { sketch: sk, reverse: false, offset: s("0"), mid: false, surface: None }));
        }
        _ => {
            let _ = sk;
            let l = d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed([60., 0., 0.]), b: PointRef::Fixed([60., 100., 0.]), start: s("0"), end: s("0") });
            FeatureKind::StructMember(fenkra_core::StructMember {
                paths: vec![fenkra_core::CurveRef::Ref(l)],
                family: s("Tubo redondo"),
                designation: s("60,3x3,6"),
                kind: fenkra_core::SectionKind::TuboRedondo,
                dims: vec![s("60.3"), s("3.6")],
                anchor: 0,
                angle: s("0"),
                off_x: s("0"),
                off_y: s("0"),
                ext1: s("0"),
                ext2: s("0"),
                corner: fenkra_core::CornerMode::MeiaEsquadria,
                gap: s("0"),
                joints: vec![],
                material: String::new(),
                mirror: false,
                tube_bend: None,
                fit: Default::default(),
            })
        }
    };
    (d, k)
}

fn esperar(c: &mut Cena) {
    for _ in 0..500 {
        c.passo(vec![]);
        if c.app.gen_done >= c.app.gen_sent {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    c.passo(vec![]);
}

/// Abre o comando novo como a barra abre.
fn abrir(c: &mut Cena, familia: &str) -> Id {
    let (d, k) = caso(familia);
    c.app.load_doc_pub(d, None);
    c.app.request_recompute();
    esperar(c);
    let antes = c.app.open.doc.clone();
    let id = c.app.open.doc.add_feature(k);
    c.app.start_session(id, true, Some(antes));
    c.app.request_recompute();
    c.app.scene_dirty = true;
    esperar(c);
    id
}

/// Meio do botão com o texto dado, lido da árvore de acessibilidade do quadro.
fn botao(c: &mut Cena, texto: &str) -> egui::Pos2 {
    c.ctx.enable_accesskit();
    c.passo(vec![]);
    let saida = c.passo(vec![]);
    let nos = saida.platform_output.accesskit_update.expect("acessibilidade ligada").nodes;
    let r = nos
        .iter()
        .filter(|(_, n)| n.role() == egui::accesskit::Role::Button && n.label().is_some_and(|l| l.contains(texto)))
        .find_map(|(_, n)| n.bounds())
        .unwrap_or_else(|| panic!("botão {texto} no painel; há {:?}", nos.iter().filter_map(|(_, n)| (n.role() == egui::accesskit::Role::Button).then(|| n.label())).collect::<Vec<_>>()));
    c.ctx.disable_accesskit();
    egui::pos2((r.x0 + r.x1) as f32 / 2., (r.y0 + r.y1) as f32 / 2.)
}

fn tecla(key: egui::Key, modifiers: egui::Modifiers) -> Vec<egui::Event> {
    vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }]
}

fn sem_realce(c: &Cena, id: Id, quando: &str) {
    assert!(!c.app.ultimos_realces.contains(&id), "{quando}: a cena ainda acende o recurso {:?}", c.app.ultimos_realces);
    assert!(c.app.picks.is_empty(), "{quando}: sobrou seleção no 3D");
}

#[test]
fn concluir_pelo_botao_apaga_o_realce_no_mesmo_quadro_em_toda_familia() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
    for familia in ["chanfro", "filete", "chapa", "estrutural"] {
        let mut c = Cena::nova();
        let id = abrir(&mut c, familia);
        let p = botao(&mut c, "Concluir");
        c.clicar(p);
        // B568: comando com prévia leve espera o cálculo inteiro antes de fechar
        esperar(&mut c);
        assert!(c.app.session.is_none(), "{familia}: concluiu");
        sem_realce(&c, id, familia);
        assert!(c.app.realces_3d().is_empty(), "{familia}: com o mouse parado onde clicou, {:?}", c.app.realces_3d());
        // recalcular, desfazer e refazer não reacendem
        c.app.request_recompute();
        c.app.scene_dirty = true;
        esperar(&mut c);
        assert!(c.app.realces_3d().is_empty(), "{familia} recalculado");
        for k in [egui::Key::Z, egui::Key::Y] {
            c.passo(tecla(k, egui::Modifiers::COMMAND));
            esperar(&mut c);
            assert!(c.app.realces_3d().is_empty(), "{familia} depois de {k:?}: {:?}", c.app.realces_3d());
        }
    }
}

#[test]
fn chanfro_concluido_por_enter_aplicar_e_cancelar_nao_fica_aceso() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
    let mut c = Cena::nova();
    let id = abrir(&mut c, "chanfro");
    c.passo(tecla(egui::Key::Enter, Default::default()));
    esperar(&mut c);
    assert!(c.app.session.is_none(), "Enter concluiu");
    sem_realce(&c, id, "Enter");

    let mut c = Cena::nova();
    let id = abrir(&mut c, "chanfro");
    let p = botao(&mut c, "Aplicar e continuar");
    c.clicar(p);
    esperar(&mut c);
    sem_realce(&c, id, "Aplicar e continuar");

    let mut c = Cena::nova();
    let id = abrir(&mut c, "chanfro");
    let p = botao(&mut c, "Cancelar");
    c.clicar(p);
    sem_realce(&c, id, "Cancelar");
    assert!(c.app.realces_3d().is_empty(), "{:?}", c.app.realces_3d());
}

/// Concluir o esboço também devolve a peça normal; a árvore continua marcando o recurso atual.
#[test]
fn esboco_concluido_nao_fica_aceso() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
    let mut c = Cena::nova();
    let (d, sk) = bloco();
    c.app.load_doc_pub(d, None);
    esperar(&mut c);
    c.app.begin_sketch(sk);
    esperar(&mut c);
    c.app.finish_sketch();
    c.passo(vec![]);
    c.passo(vec![]);
    assert!(c.app.realces_3d().is_empty(), "{:?}", c.app.realces_3d());
}

/// Controles e textos do painel de comando: nenhum passa da borda dele, nas duas telas e nos dois
/// idiomas.
#[test]
fn painel_do_comando_sem_corte_em_1280_e_1920_nos_dois_idiomas() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
    for (largura, altura) in [(1280., 800.), (1920., 1009.)] {
        for ingles in [false, true] {
            for familia in ["chanfro", "filete", "chapa", "estrutural"] {
                let mut c = Cena::nova();
                c.tela = egui::vec2(largura, altura);
                c.app.settings.english = ingles;
                abrir(&mut c, familia);
                let borda = c.app.settings.coluna_largura as f64;
                c.ctx.enable_accesskit();
                c.passo(vec![]);
                let saida = c.passo(vec![]);
                let nos = saida.platform_output.accesskit_update.expect("acessibilidade ligada").nodes;
                use egui::accesskit::Role;
                let cortados: Vec<String> = nos
                    .iter()
                    .filter(|(_, n)| matches!(n.role(), Role::Button | Role::CheckBox | Role::RadioButton | Role::Label | Role::TextInput))
                    .filter_map(|(_, n)| n.bounds().map(|r| (r, n.label().or(n.value()).unwrap_or_default().to_string())))
                    // a barra de cima (abas de bancada) atravessa a coluna e não é do painel
                    // o medidor de quadros fica sobre a vista, não no painel
                    .filter(|(_, t)| !t.contains("quadros/s") && !t.contains("frames/s"))
                    .filter(|(r, _)| r.y0 > 70. && r.x0 < borda - 4. && r.x1 > borda + 1.)
                    .map(|(r, t)| format!("{t} ({:.0}..{:.0})", r.x0, r.x1))
                    .collect();
                assert!(cortados.is_empty(), "{familia} {largura} inglês={ingles}: passa de {borda}: {cortados:?}");
                c.ctx.disable_accesskit();
            }
        }
    }
    crate::i18n::set_english(false);
}

fn textos(saida: &egui::FullOutput) -> Vec<String> {
    fn andar(f: &egui::Shape, v: &mut Vec<String>) {
        match f {
            egui::Shape::Text(t) => v.push(t.galley.text().to_string()),
            egui::Shape::Vec(l) => l.iter().for_each(|f| andar(f, v)),
            _ => {}
        }
    }
    let mut v = vec![];
    saida.shapes.iter().for_each(|s| andar(&s.shape, &mut v));
    v
}

#[test]
fn filete_aberto_mostra_uma_so_faixa_de_instrucao() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
    let mut c = Cena::nova();
    abrir(&mut c, "filete");
    let saida = c.passo(vec![]);
    let faixas: Vec<String> = textos(&saida).into_iter().filter(|t| t.contains("Enter conclui") || t.contains("Esc cancela")).collect();
    assert_eq!(faixas.len(), 1, "{faixas:?}");
    assert!(faixas[0].starts_with("1 aresta escolhida"), "{faixas:?}");
}

/// Meio da linha do recurso na árvore, no último quadro.
fn linha_na_arvore(c: &Cena, id: Id) -> egui::Pos2 {
    let widget = crate::teclado::linhas_da_arvore(&c.ctx).into_iter().find(|l| l.0 == id).expect("linha na árvore").1;
    c.ctx.read_response(widget).expect("linha desenhada").rect.center()
}

/// O defeito como era: ao fechar o comando, a árvore reaparece no lugar do painel e a linha do chanfro nasce sob
/// o mouse parado, que a acende como se a pessoa a tivesse apontado. O mouse fica em cima dessa linha, e não no
/// Concluir: no quadro do clique o botão pode estar longe de qualquer linha, e aí o defeito não aparece.
#[test]
fn sem_a_correcao_o_chanfro_ficava_aceso_depois_de_concluir() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
    let conclui = |mouse: Option<egui::Pos2>, sem_correcao: bool| {
        let mut c = Cena::nova();
        let id = abrir(&mut c, "chanfro");
        if let Some(p) = mouse {
            c.passo(vec![egui::Event::PointerMoved(p)]);
        }
        SEM_CORRECAO_B608.store(sem_correcao, std::sync::atomic::Ordering::Relaxed);
        c.passo(tecla(egui::Key::Enter, Default::default()));
        esperar(&mut c);
        for _ in 0..3 {
            c.passo(vec![]);
        }
        SEM_CORRECAO_B608.store(false, std::sync::atomic::Ordering::Relaxed);
        assert!(c.app.session.is_none(), "concluiu");
        (c, id)
    };
    let (c, id) = conclui(None, false);
    let p = linha_na_arvore(&c, id);

    let (c, id) = conclui(Some(p), true);
    assert!(c.app.ultimos_realces.contains(&id), "o defeito relatado: {:?}", c.app.ultimos_realces);

    let (mut c, id) = conclui(Some(p), false);
    sem_realce(&c, id, "mouse parado sobre a linha");
    // a linha está mesmo ali: quando a pessoa mexe o mouse sobre ela, a peça acende
    c.passo(vec![egui::Event::PointerMoved(p + egui::vec2(10., 0.))]);
    c.passo(vec![]);
    assert!(c.app.ultimos_realces.contains(&id), "apontar a linha acende: {:?}", c.app.ultimos_realces);
}

/// Aba aberta: a prévia é o volume da aba (triângulos para o sólido translúcido), não a caixa dela.
#[test]
fn previa_da_aba_e_um_solido_e_nao_uma_caixa() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let s = |v: &str| v.to_string();
    let mut d = fenkra_core::Document::new("aba");
    d.sheet = Some(fenkra_core::SheetParams { thickness: s("2"), radius: s("2"), k: s("0.44"), flat: false, ..Default::default() });
    let mut data = fenkra_core::SketchData::default();
    data.add_rect(&mut || d.alloc(), [0., 0.], [100., 50.], false);
    let sk = d.add_feature(fenkra_core::FeatureKind::Sketch(fenkra_core::Sketch { plane: fenkra_core::PlaneRef::Origin(fenkra_core::OriginPlane::XY), data }));
    d.add_feature(fenkra_core::FeatureKind::SmWall(fenkra_core::SmWall { sketch: sk, reverse: false, offset: String::new(), mid: false, surface: None }));
    let aba = d.add_feature(fenkra_core::FeatureKind::SmFlange(fenkra_core::SmFlange { edge: [100., 25., 2.], length: s("20"), angle: s("90"), radius: None, off1: s("5"), off2: s("5"), flip: false, relief: None, relief_kind: 0, side: 0, miter: false, min_gap: true, edge_key: None }));
    let r = {
        let mut cache = fenkra_solidos::Cache::default();
        cache.leve = Some(aba);
        fenkra_solidos::recompute_cached(&d, &mut cache)
    };
    let v = r.previas.iter().find(|v| v.feature == aba).expect("prévia da aba");
    assert!(v.triangulos.len() >= 12, "{} triângulos", v.triangulos.len());
    assert!(v.caixas.is_empty());
}
