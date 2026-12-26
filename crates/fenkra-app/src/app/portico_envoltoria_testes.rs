// SPDX-License-Identifier: LGPL-2.1-or-later
//! B636: a envoltória da tela é a da linha de comando; campo vazio não vira zero calado; o rodapé não
//! recebe a carga do travessão.

use crate::st_envoltoria_ui::{aplicar, calcular, campos_da_demo, caso_da_tela, documento_da_demo, valor, Campos, Estado};
use fenkra_core::{Document, Id};
use fenkra_solidos::st_envoltoria::{recusa_no_travessao, sugestao, Gravada};
use serde_json::json;

fn nomes(d: &Document, ids: &[Id]) -> Vec<String> {
    ids.iter().map(|id| d.name_of(*id)).collect()
}

#[test]
fn tela_e_linha_de_comando_dao_o_mesmo_resultado() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let _g = crate::pmi_nota_cmd::tests::SERIE.lock().unwrap_or_else(|e| e.into_inner());
    let d = documento_da_demo();
    let c = campos_da_demo(&d);
    let (caso, faltas) = caso_da_tela(&d, &c, 250., 1.);
    assert!(faltas.is_empty(), "{faltas:?}");
    let tela = calcular(&d, &caso, 485., &|| false).unwrap();

    let pasta = std::env::temp_dir().join(format!("fenkra-b636-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&pasta);
    std::fs::create_dir_all(&pasta).unwrap();
    std::fs::write(pasta.join("peca.fkp"), d.to_json()).unwrap();
    let mut s = fenkra_cli::Sessao::nova(fenkra_cli::pasta::Pasta::nova(&pasta).unwrap(), fenkra_cli::Isolamento::Local);
    s.executar("abrir", &json!({ "arquivo": "peca.fkp" })).unwrap();
    let r = s
        .executar(
            "analisar_estrutura",
            &json!({
                "piso": nomes(&d, &c.piso), "escada": nomes(&d, &c.escada), "guarda": nomes(&d, &c.guarda),
                "travessao_superior": nomes(&d, &c.trav), "degraus": nomes(&d, &c.degraus),
                "carga_piso": 3, "permanente": 0.5, "guarda_horizontal": 0.88, "guarda_vertical": 0,
                "plataforma_horizontal": 500, "deixar_soltas": true,
            }),
        )
        .unwrap();
    let barras = r["barras"].as_array().unwrap();
    assert_eq!(barras.len(), tela.saida.linhas.len(), "{r}");
    for l in &tela.saida.linhas {
        let nome = d.name_of(l.comando);
        let b = barras.iter().find(|b| b["membro"] == nome.as_str() && b["barra"] == l.linha + 1).unwrap_or_else(|| panic!("sem {nome} {}", l.linha + 1));
        assert!((b["utilizacao"].as_f64().unwrap() - l.util).abs() < 0.002, "{b} {}", l.util);
        assert_eq!(b["situacao"], l.situacao, "{b}");
        assert_eq!(b["combinacao"], l.combinacao.as_str(), "{b}");
    }
    // com a peça guardando os campos, o pedido vazio dá o mesmo resultado e diz de onde veio
    let mut com_dados = d.clone();
    let id = |ids: &[Id]| ids.iter().map(|i| i.0).collect::<Vec<_>>();
    let mut g = Gravada { deixar_soltas: true, ..Gravada::default() };
    for (k, t) in [("carga_piso", "3"), ("permanente", "0,5"), ("guarda_horizontal", "0,88"), ("guarda_vertical", "0"), ("plataforma_horizontal", "500")] {
        g.valores.insert(k.into(), t.into());
    }
    for (k, ids) in [("piso", id(&c.piso)), ("guarda", id(&c.guarda)), ("travessao_superior", id(&c.trav))] {
        g.membros.insert(k.into(), ids);
    }
    g.gravar(&mut com_dados);
    std::fs::write(pasta.join("com.fkp"), com_dados.to_json()).unwrap();
    s.executar("abrir", &json!({ "arquivo": "com.fkp" })).unwrap();
    let r2 = s.executar("analisar_estrutura", &json!({})).unwrap();
    assert_eq!(r2["barras"], r["barras"], "{r2}");
    assert_eq!(r2["origem_dos_valores"]["carga_piso"], "gravado na peça");
    assert_eq!(r2["origem_dos_valores"]["gama_g"], "padrão");
    let r3 = s.executar("analisar_estrutura", &json!({ "carga_piso": 6 })).unwrap();
    assert_eq!(r3["origem_dos_valores"]["carga_piso"], "pedido");
    assert_eq!(r3["carga_piso_kN_m2"], 6.0);
    let _ = std::fs::remove_dir_all(&pasta);
}

#[test]
fn campo_vazio_sai_como_nao_considerado() {
    let d = documento_da_demo();
    let mut c = Campos::default();
    c.sugerir(&d);
    assert!(c.cargas.iter().all(|t| valor(&d, t) == Ok(None)));
    // zero digitado é outra coisa: a pessoa disse zero
    assert_eq!(valor(&d, "0"), Ok(Some(0.)));
    assert_eq!(valor(&d, "0,88"), Ok(Some(0.88)));
    assert!(valor(&d, "-1").is_err());
    // carga preenchida sem quem a receba não passa calada
    c.cargas[0] = "3".into();
    let (_, faltas) = caso_da_tela(&d, &c, 250., 1.);
    assert_eq!(faltas.len(), 1, "{faltas:?}");
}

#[test]
fn rodape_nao_recebe_carga_de_travessao() {
    let d = documento_da_demo();
    let s = sugestao(&d);
    assert_eq!(nomes(&d, &s.trav), ["Guarda-corpo: travessão superior"]);
    // as travessas da estrutura não são travessão
    assert!(!nomes(&d, &s.guarda).iter().any(|n| n == "Travessas") && recusa_no_travessao("Travessas").is_some());
    assert!(nomes(&d, &s.guarda).iter().any(|n| n.ends_with("rodapé")), "o rodapé liga por encosto");
    for n in ["Guarda-corpo: rodapé", "Guarda-corpo: montantes", "Guarda-corpo: tampas dos montantes", "Guarda-corpo: travessão intermediário"] {
        assert!(recusa_no_travessao(n).is_some(), "{n}");
    }
    assert!(recusa_no_travessao("Guarda-corpo esquerdo: travessão superior").is_none());
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let c = campos_da_demo(&d);
    let (caso, _) = caso_da_tela(&d, &c, 250., 1.);
    let mont = caso.montar(&d).unwrap();
    let combos = caso.combinacoes(&d, &mont);
    let mut vistas = 0;
    for (nome, elu, _) in combos.iter().filter(|x| x.0.starts_with("guarda-corpo")) {
        assert!(!nome.contains("rodapé"), "{nome}");
        for (k, o) in mont.origem.iter().enumerate() {
            if d.name_of(o.0).ends_with("rodapé") {
                assert_eq!(elu.q[k], combos[0].1.q[k], "{nome}");
                vistas += 1;
            }
        }
    }
    assert!(combos.iter().any(|x| x.0.starts_with("guarda-corpo")) && (vistas > 0 || mont.deixadas.iter().any(|n| n.contains("rodapé"))));
}

fn app_com_demo() -> crate::app::App {
    std::env::set_var("FENKRA_DEMO_TESTE", "1");
    let mut app = crate::app::App::new(&eframe::CreationContext::_new_kittest(eframe::egui::Context::default()));
    app.load_doc_pub(documento_da_demo(), None);
    app
}

#[test]
fn envoltoria_volta_ao_reabrir_e_desfaz() {
    let _g = crate::pmi_nota_cmd::tests::SERIE.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = app_com_demo();
    let antigo = app.doc().to_json();
    // abrir o painel sem mexer não escreve nada: o arquivo salva igual
    let mut st = Estado::default();
    st.sincronizar(&app);
    let sugeridos = st.campos.clone();
    aplicar(&mut app, &mut st);
    assert_eq!(app.doc().to_json(), antigo);
    assert_eq!(Gravada::ler(app.doc()), None);

    st.campos.cargas[0] = "3".into();
    st.campos.coeficientes[1] = "1,4".into();
    st.campos.piso = app.doc().features.iter().filter(|f| f.name == "Vigas").map(|f| f.id).collect();
    let preenchidos = st.campos.clone();
    aplicar(&mut app, &mut st);
    assert!(Gravada::ler(app.doc()).is_some());

    // salvar e abrir
    let reaberto = Document::from_json(&app.doc().to_json()).unwrap();
    let mut outro = app_com_demo();
    outro.load_doc_pub(reaberto, None);
    let mut st2 = Estado::default();
    st2.sincronizar(&outro);
    assert_eq!(st2.campos, preenchidos);

    app.undo();
    st.sincronizar(&app);
    assert_eq!(st.campos, sugeridos);
    assert_eq!(Gravada::ler(app.doc()), None);
    app.redo();
    st.sincronizar(&app);
    assert_eq!(st.campos, preenchidos);
}

#[test]
fn coeficiente_mudado_muda_o_resultado_na_proporcao() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let _g = crate::pmi_nota_cmd::tests::SERIE.lock().unwrap_or_else(|e| e.into_inner());
    let d = documento_da_demo();
    let mut c = campos_da_demo(&d);
    let (caso, _) = caso_da_tela(&d, &c, 250., 1.);
    assert_eq!((caso.gg, caso.gq, caso.limite), (1.25, 1.5, 350.));
    let antes = calcular(&d, &caso, 485., &|| false).unwrap();
    // os dois em dobro: todas as cargas majoradas dobram, e a análise é linear
    c.coeficientes = ["2,5".into(), "3".into(), String::new()];
    let (caso, faltas) = caso_da_tela(&d, &c, 250., 1.);
    assert!(faltas.is_empty(), "{faltas:?}");
    let depois = calcular(&d, &caso, 485., &|| false).unwrap();
    assert_eq!(depois.coeficientes, [2.5, 3., 350.]);
    assert_eq!(antes.saida.linhas.len(), depois.saida.linhas.len());
    for (a, b) in antes.saida.linhas.iter().zip(&depois.saida.linhas) {
        assert_eq!((a.comando, a.linha), (b.comando, b.linha));
        assert!((b.m - 2. * a.m).abs() <= 1e-6 * a.m.max(1.), "{} {}", a.m, b.m);
        assert!((b.flecha - a.flecha).abs() <= 1e-9, "a flecha é sem majorar");
    }
    c.coeficientes[0] = "0".into();
    assert_eq!(caso_da_tela(&d, &c, 250., 1.).1.len(), 1);
}
