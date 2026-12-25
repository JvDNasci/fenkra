// SPDX-License-Identifier: LGPL-2.1-or-later
//! B631: verificação das soldas na peça de demonstração: valores à mão, desfazer e refazer, salvar e
//! abrir, e a janela desenhada.

use super::*;
use fenkra_solidos::st_portico_doc::CasoPortico;
use fenkra_solidos::st_verifica_solda::{verificar_documento, Estado, SoldaVerificada};

fn app_com_soldas() -> App {
    std::env::set_var("FENKRA_DEMO_TESTE", "1");
    let mut app = App::new(&eframe::CreationContext::_new_kittest(egui::Context::default()));
    crate::st_portico_ui::demo_soldas(&mut app);
    app
}

fn soldas(app: &App) -> Vec<SoldaVerificada> {
    verificar_documento(app.doc(), &Default::default())
}

#[test]
fn soldas_da_demonstracao_batem_com_a_mao() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let _g = crate::pmi_nota_cmd::tests::SERIE.lock().unwrap_or_else(|e| e.into_inner());
    let app = app_com_soldas();
    let r = fenkra_solidos::recompute(app.doc());
    for f in &app.doc().features {
        assert!(!matches!(r.status.get(&f.id), Some(fenkra_solidos::Status::Error(_))), "{}: {:?}", f.name, r.status.get(&f.id));
    }
    let v = soldas(&app);
    assert_eq!(v.len(), 3, "{v:?}");
    let de = |n: &str| v.iter().find(|s| s.nome == n).unwrap_or_else(|| panic!("sem {n}"));
    // Quadrado de lado a, F para baixo com alavanca d até a face: Ix = 2a³/3; q = √((F·d·(a/2)/Ix)² + (F/4a)²)
    // cima: a = 50, F = 3000, d = 400 − 30 = 370: Ix = 83333; M·y/Ix = 333,0; F/4a = 15,0; q = 333,3 N/mm
    // baixo: a = 40, F = 3500, d = 350 − 30 = 320: Ix = 42667; 525,0; 21,9; q = 525,5 N/mm
    let (cima, baixo) = (de("Solda do braço de cima"), de("Solda do braço de baixo"));
    assert!((cima.q - 333.3).abs() < 0.5 && (baixo.q - 525.5).abs() < 0.6, "{} {}", cima.q, baixo.q);
    // resistência: menor entre 0,6·0,7·a·485/1,35 e 0,6·a·250/1,1: 136,4 N/mm por mm de perna
    // cima: 333,3/681,8 = 48,9 %; baixo: 525,5/272,7 = 192,7 %, e pede perna de 3,85 mm
    assert!((cima.aproveitamento.unwrap() - 0.489).abs() < 0.002);
    assert_eq!(baixo.estado, Estado::Reprovada);
    assert!((baixo.perna_necessaria.unwrap() - 3.85).abs() < 0.02, "{:?}", baixo.perna_necessaria);
    assert_eq!(de("Solda da base").estado, Estado::Verificada);
}

#[test]
fn desfazer_refazer_salvar_e_abrir_nao_mudam_a_conta() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let _g = crate::pmi_nota_cmd::tests::SERIE.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = app_com_soldas();
    let antes = soldas(&app);
    // a mesma sequência da janela: mudar a carga e soltar uma ponta, num passo só do histórico
    let braco = app.doc().features.iter().find(|f| f.name == "Braço de cima").unwrap().id;
    let mut caso = CasoPortico::ler(app.doc());
    caso.por_carga([400., 0., 600.], [0., 0., -1500., 0., 0., 0.]);
    caso.por_articulacao((braco, 0), true, true);
    let velho = app.open.doc.clone();
    caso.gravar(&mut app.open.doc);
    app.push_undo_pub(velho);
    let depois = soldas(&app);
    assert_ne!(antes, depois);
    app.undo();
    assert!(CasoPortico::ler(app.doc()).articuladas.is_empty());
    assert_eq!(soldas(&app), antes);
    app.redo();
    assert_eq!(CasoPortico::ler(app.doc()), caso);
    assert_eq!(soldas(&app), depois);
    // salvar e abrir
    let d = Document::from_json(&app.doc().to_json()).unwrap();
    assert_eq!(CasoPortico::ler(&d), caso);
    assert_eq!(verificar_documento(&d, &Default::default()), depois);
}

#[test]
fn janela_desenha_enquanto_calcula_e_depois() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let _g = crate::pmi_nota_cmd::tests::SERIE.lock().unwrap_or_else(|e| e.into_inner());
    let ctx = egui::Context::default();
    let mut app = app_com_soldas();
    let doc = app.doc().clone();
    crate::st_portico_ui::abrir(&ctx);
    let mut pronta = false;
    for _ in 0..600 {
        let mut saida = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600., 1000.))), ..Default::default() }, |ui| {
            let c = ui.ctx().clone();
            crate::st_portico_ui::window(&mut app, &c);
        });
        saida.textures_delta.clear();
        if crate::st_portico_ui::soldas_prontas(&ctx) {
            pronta = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(pronta, "a verificação não terminou em 30 s");
    assert!(*app.doc() == doc, "abrir a janela não muda a peça");
}
