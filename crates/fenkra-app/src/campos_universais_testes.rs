// SPDX-License-Identifier: LGPL-2.1-or-later
//! B561/B577: percorre os painéis de comando e falha se um campo de seleção ficar fora da caixa comum
//! (lista ▾ solta) ou se um rótulo mostrar coordenada.

/// Os painéis de comando, lidos como texto.
const PAINEIS: &[(&str, &str)] = &[
    ("chapa_b35_ui.rs", include_str!("chapa_b35_ui.rs")),
    ("chapa_canto_ui.rs", include_str!("chapa_canto_ui.rs")),
    ("chapa_laco_ui.rs", include_str!("chapa_laco_ui.rs")),
    ("chapa_unif_ui.rs", include_str!("chapa_unif_ui.rs")),
    ("chapa_aba_limites_ui.rs", include_str!("chapa_aba_limites_ui.rs")),
    ("edicao_direta_ui.rs", include_str!("edicao_direta_ui.rs")),
    ("editor.rs", include_str!("editor.rs")),
    ("feat_ui.rs", include_str!("feat_ui.rs")),
    ("geo_ui.rs", include_str!("geo_ui.rs")),
    ("plastico_rec_ui.rs", include_str!("plastico_rec_ui.rs")),
    ("st_ligacao_ui.rs", include_str!("st_ligacao_ui.rs")),
    ("st_coletor_ui.rs", include_str!("st_coletor_ui.rs")),
    ("st_placas_ui.rs", include_str!("st_placas_ui.rs")),
    ("st_solda_ui.rs", include_str!("st_solda_ui.rs")),
];

/// Listas ▾ que podem existir nos painéis: opções (norma, tipo, coletor de destino) e o editor de um
/// item **dentro** da caixa. Lista nova de seleção não entra aqui: use `campo_unico` ou
/// `geo_ui::bag_contrato`.
const LISTAS_PERMITIDAS: &[(&str, &[&str])] = &[
    // editores de item da caixa
    (
        "editor.rs",
        &[
            "from_id_salt(id)",
            "from_id_salt(\"eixo\")",
            "from_id_salt(\"alvo\")",
            "from_id_salt(\"mat\")",
            "from_id_salt(\"tipo\")",
            "from_id_salt((id, \"tex\"))",
            "from_id_salt((id, \"acab\"))",
            "from_id_salt((id, \"tabela_cores\"))",
            "from_id_salt(\"subst_all\")",
            "from_id_salt((\"un\", p.id.0))",
            "from_id_salt(\"esc_norma\")",
            "from_id_salt(\"norma_rosca\")",
            "from_id_salt(\"tam_rosca\")",
        ],
    ),
    ("geo_ui.rs", &["from_id_salt(salt)", "from_id_salt(\"g_swk\")"]),
    // a lista no ✎ da ponta do membro e o modelo da dobradiça; o tipo de canto na edição de vários
    ("st_ligacao_ui.rs", &["from_id_salt(id)", "from_id_salt(\"lig_modelo\")"]),
    ("st_coletor_ui.rs", &["from_id_salt(\"st_varios_canto\")"]),
    ("feat_ui.rs", &["from_id_salt((\"secoes\", i))", "from_id_salt(\"th_spec\")", "from_id_salt(\"smb_pos\")", "from_id_salt(\"sms_tipo\")", "from_id_salt(\"smf_tab\")"]),
];

#[test]
fn nenhum_painel_tem_lista_de_selecao_fora_da_caixa() {
    for (arquivo, texto) in PAINEIS {
        let permitidas = LISTAS_PERMITIDAS.iter().find(|p| p.0 == *arquivo).map_or(&[] as &[&str], |p| p.1);
        let codigo = texto.split("#[cfg(test)]").next().unwrap_or("");
        for (n, linha) in codigo.lines().enumerate() {
            if linha.contains("ComboBox::from_id") {
                assert!(permitidas.iter().any(|p| linha.contains(p)), "{arquivo}:{}: lista ▾ fora da caixa de seleção comum (use campo_unico): {}", n + 1, linha.trim());
            }
        }
    }
}

#[test]
fn nenhum_rotulo_de_painel_mostra_coordenada() {
    for (arquivo, texto) in PAINEIS {
        let codigo = texto.split("#[cfg(test)]").next().unwrap_or("");
        for (n, linha) in codigo.lines().enumerate() {
            // a coordenada só pode ir na dica (hover ou a variável `dica`)
            if linha.contains("app::p3(") {
                let na_dica = linha.contains("on_hover") || linha.contains("let dica") || linha.contains("Ponto de referência");
                assert!(na_dica, "{arquivo}:{}: coordenada fora da dica: {}", n + 1, linha.trim());
                assert!(!linha.contains("RichText::new(format!(\"{}\", crate::app::p3"), "{arquivo}:{}", n + 1);
            }
        }
    }
}

#[test]
fn ponto_por_coordenadas_nao_vira_nome() {
    let d = fenkra_core::Document::new("b577");
    let nome = crate::geo_ui::point_name(&d, &fenkra_core::PointRef::Fixed([12.5, -3., 40.]));
    assert!(!nome.chars().any(|c| c.is_ascii_digit()), "{nome}");
}

/// B577: ponto de sketch, referência perdida e aresta sem chave não mostram número interno nem contagem.
#[test]
fn rotulo_sem_numero_interno() {
    use fenkra_core::{CurveRef, Document, FeatureKind, Id, PlaneRef, PointRef};
    let mut d = Document::new("b577");
    let sk = d.add_feature(FeatureKind::Sketch(Default::default()));
    let nome = crate::geo_ui::point_name(&d, &PointRef::SketchPoint { sketch: sk, point: Id(987) });
    let perdido = crate::geo_ui::point_name(&d, &PointRef::Ref(Id(4321)));
    let plano = crate::scene::plane_ref_name(&d, &PlaneRef::Datum(Id(4321)));
    let aresta = crate::geo_ui::curve_name(&d, &CurveRef::Edge(vec![[1.5, 2.5, 3.5], [4.5, 2.5, 3.5]]));
    for t in [&nome, &perdido, &plano, &aresta] {
        assert!(!t.contains('#') && !t.contains("987") && !t.contains("4321") && !t.contains("pontos)") && !t.contains("2.5"), "{t}");
    }
}

fn quadro(ctx: &eframe::egui::Context, sel: u64, eventos: Vec<eframe::egui::Event>, f: impl FnOnce(&mut eframe::egui::Ui)) {
    use eframe::egui;
    let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600., 600.))), events: eventos, ..Default::default() };
    let mut f = Some(f);
    let mut saida = ctx.run_ui(raw, |root| {
        let mut ui = root.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(egui::pos2(8., 8.), egui::vec2(380., 580.))));
        crate::campos::inicio(ui.ctx(), 1, sel);
        if let Some(f) = f.take() {
            f(&mut ui);
        }
        crate::campos::fim(ui.ctx());
    });
    saida.textures_delta.clear();
}

/// Campo de um elemento: o clique novo troca o escolhido; o item marcado sai com Del.
#[test]
fn a_caixa_de_um_elemento_troca_no_clique_e_esvazia_no_del() {
    use eframe::egui;
    use fenkra_core::PlaneRef;
    let d = fenkra_core::Document::new("b561");
    let ctx = egui::Context::default();
    let mut p = crate::slots::plane();
    let desenha = |p: &mut PlaneRef, clicados: Vec<PlaneRef>, ui: &mut egui::Ui| {
        let nome = |x: &PlaneRef| format!("{x:?}");
        let c = crate::campo_unico::Unico { salt: "pl", label: "Plano", espera: crate::entradas::Espera::Plano, vazio: Some(crate::slots::plane()), nome: &nome, menu: None, so_3d: false, doc: Some(&d) };
        crate::campo_unico::um(ui, c, p, &clicados, &mut |_, _| {});
    };
    let xy = PlaneRef::Origin(fenkra_core::OriginPlane::XY);
    let xz = PlaneRef::Origin(fenkra_core::OriginPlane::XZ);
    quadro(&ctx, 0, vec![], |ui| desenha(&mut p, vec![], ui));
    assert!(crate::campo_unico::vistas(&ctx).iter().any(|s| s == "pl"));
    quadro(&ctx, 1, vec![], |ui| desenha(&mut p, vec![xy], ui));
    assert_eq!(p, xy);
    // trocar: clica no rótulo (foco) e escolhe outro plano
    crate::campos::focar(&ctx, crate::geo_ui::id_do_campo("pl"));
    quadro(&ctx, 2, vec![], |ui| desenha(&mut p, vec![xz], ui));
    assert_eq!(p, xz);
    crate::caixa_selecao::guardar_marcas(&ctx, "pl", crate::caixa_selecao::Marcas { marcados: vec![0], ancora: Some(0) });
    crate::campos::focar(&ctx, crate::geo_ui::id_do_campo("pl"));
    let del = egui::Event::Key { key: egui::Key::Delete, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
    quadro(&ctx, 2, vec![del], |ui| desenha(&mut p, vec![], ui));
    assert_eq!(p, crate::slots::plane(), "Del esvazia o campo de um elemento");
}

/// B561: listas da montagem na mesma caixa: marcar e Del tira, e o clique do 3D não entra aqui.
#[test]
fn lista_da_montagem_marca_e_tira_na_caixa_comum() {
    use eframe::egui;
    let ctx = egui::Context::default();
    let mut pecas = vec![fenkra_core::Id(1), fenkra_core::Id(2), fenkra_core::Id(3)];
    let nome = |x: &fenkra_core::Id| format!("Peça {}", x.0);
    let mut sairam = vec![];
    quadro(&ctx, 1, vec![], |ui| sairam = crate::campo_unico::so_tirar(ui, "b561_pecas", "Peças afetadas", &mut pecas, &nome));
    assert!(sairam.is_empty() && pecas.len() == 3);
    assert!(crate::campo_unico::vistas(&ctx).iter().any(|x| x == "b561_pecas"));
    let mut m = crate::caixa_selecao::Marcas::default();
    m.clicar(0, false, false);
    m.clicar(2, true, false);
    crate::caixa_selecao::guardar_marcas(&ctx, "b561_pecas", m);
    // o mouse sobre a caixa: o Del é dela
    let del = egui::Event::Key { key: egui::Key::Delete, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    quadro(&ctx, 1, vec![egui::Event::PointerMoved(egui::pos2(60., 60.)), del], |ui| sairam = crate::campo_unico::so_tirar(ui, "b561_pecas", "Peças afetadas", &mut pecas, &nome));
    assert_eq!(pecas, vec![fenkra_core::Id(2)]);
    assert_eq!(sairam, vec![fenkra_core::Id(1), fenkra_core::Id(3)]);
}
