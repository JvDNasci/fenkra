// SPDX-License-Identifier: LGPL-2.1-or-later
use super::*;
use fenkra_solidos::hole_table;

fn com_demo(nome: &str) -> (AsmState, std::path::PathBuf) {
    let d = std::env::temp_dir().join(format!("fenkra_fileira_ui_{nome}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let mut st = AsmState::new(Assembly::new("t"), Some(d.join("f.fka")));
    demo(&mut st, nome);
    (st, d)
}

fn furos_da_pele(st: &mut AsmState, d: &std::path::Path) -> usize {
    st.refresh();
    hole_table(&st.cache.get(&d.join("demo_pele.fkp"), true).unwrap().doc).len()
}

#[test]
fn sem_pasta_nao_abre_e_sem_face_nada_nasce() {
    let mut st = AsmState::new(Assembly::new("t"), None);
    assert!(abrir(&mut st, None).is_err());
    let d = std::env::temp_dir();
    let mut st = AsmState::new(Assembly::new("t"), Some(d.join("nao_existe.fka")));
    abrir(&mut st, None).unwrap();
    let mut e = st.fileira.take().unwrap();
    assert!(!e.face && !e.tem_guia() && e.id.is_none() && !e.pode_concluir(&st.asm));
    aplicar(&mut st, &mut e);
    assert!(st.asm.fileiras.is_empty(), "sem face e guia não há fileira");
    // concluir com o comando incompleto mantém o painel aberto
    concluir(&mut st, e);
    assert!(st.fileira.is_some() && st.undo.is_empty());
}

#[test]
fn aberta_nao_fura_concluir_fura_e_e_um_desfazer_so() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (mut st, d) = com_demo("fileira_simples");
    // 14 na linha 1 e 13 na alternada, como no aceite do motor
    assert_eq!(st.asm.fileiras[0].pontos.len(), 27, "{:?}", st.asm.fileiras[0].avisos);
    assert_eq!(furos_da_pele(&mut st, &d), 0, "com o painel aberto as peças não mudam");
    let e = st.fileira.take().unwrap();
    let n = st.undo.len();
    concluir(&mut st, e);
    assert!(st.fileira.is_none() && st.sel.is_none(), "nada fica escolhido");
    assert_eq!(st.undo.len(), n + 1);
    assert_eq!(furos_da_pele(&mut st, &d), 27);
    // reabrir e concluir sem mudar nada não cria desfazer
    let id = st.asm.fileiras[0].id;
    abrir(&mut st, Some(id)).unwrap();
    let e = st.fileira.take().unwrap();
    concluir(&mut st, e);
    assert_eq!(st.undo.len(), n + 1);
    // reabrir, mudar e cancelar: volta tudo, inclusive os furos
    let antes = st.asm.clone();
    abrir(&mut st, Some(id)).unwrap();
    let mut e = st.fileira.take().unwrap();
    e.regra.definir_excecao(0, 3, Some(Acao::Pular));
    aplicar(&mut st, &mut e);
    assert_eq!(st.asm.fileiras[0].pontos.len(), 26);
    assert_eq!(st.asm.fileiras[0].vagas.len(), 1, "a posição pulada continua clicável");
    cancelar(&mut st, e);
    assert_eq!(st.asm, antes);
    assert_eq!(furos_da_pele(&mut st, &d), 27);
    // desfazer o Concluir tira prendedores e furos
    st.asm = st.undo.pop().unwrap();
    st.solve();
    assert!(st.asm.fileiras.is_empty());
    assert_eq!(furos_da_pele(&mut st, &d), 0);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn erro_da_regra_trava_o_concluir_e_mantem_os_prendedores() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (mut st, d) = com_demo("fileira_erro");
    let mut e = st.fileira.take().unwrap();
    e.regra.folga_ini = "400".into();
    aplicar(&mut st, &mut e);
    assert!(e.erro(&st.asm).is_some_and(|t| t.contains("comprimento da guia")));
    assert!(!e.pode_concluir(&st.asm));
    assert_eq!(st.asm.fileiras[0].pontos.len(), 27, "a prévia boa fica até a regra voltar a valer");
    e.regra.folga_ini = "20".into();
    aplicar(&mut st, &mut e);
    assert!(e.pode_concluir(&st.asm));
    // tirar a guia também trava, com o motivo escrito
    e.regra.guia = Guia::Arestas(vec![]);
    aplicar(&mut st, &mut e);
    assert!(!e.pode_concluir(&st.asm) && e.erro(&st.asm).is_some());
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn cliques_preenchem_face_e_guia() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (mut st, d) = com_demo("fileira_clique");
    let e = st.fileira.take().unwrap();
    cancelar(&mut st, e);
    // cancelar a fileira nova volta às peças da demonstração
    assert!(st.asm.fileiras.is_empty() && st.asm.nodes.len() == 2);
    st.refresh();
    let pele = st.asm.nodes[0].id;
    let body = st.view.as_ref().unwrap().bodies.iter().position(|b| b.collector == pele).unwrap();
    abrir(&mut st, None).unwrap();
    let mut e = st.fileira.take().unwrap();
    let y = (500f64 * 500. - 200. * 200.).sqrt();
    let borda = vec![[y, 200., 0.], [y, 200., 300.]];
    let aresta = Pick::Edge { body, edge: 0, mid: [y as f32, 200., 150.] };
    // só a aresta: a maior das duas faces vira apoio, a de fora do painel (raio 500 contra a lateral)
    receber(&mut st, &mut e, aresta, &borda).unwrap();
    assert!(e.face && e.tem_guia() && e.regra.comp == pele);
    let r = e.regra.apoio[0].hypot(e.regra.apoio[1]);
    assert!((r - 500.).abs() < 0.1, "apoio em {:?}", e.regra.apoio);
    // clicar de novo tira
    receber(&mut st, &mut e, aresta, &borda).unwrap();
    assert!(!e.tem_guia());
    let face = Pick::Face { body, face: 0, owner: Id(0), point: [500., 0., 150.], normal: [1., 0., 0.] };
    receber(&mut st, &mut e, face, &[]).unwrap();
    assert_eq!(e.alvo, Alvo::Guia, "depois da face vem a guia");
    receber(&mut st, &mut e, aresta, &borda).unwrap();
    assert!(receber(&mut st, &mut e, face, &[]).is_err(), "com a guia ativa a face não troca em silêncio");
    aplicar(&mut st, &mut e);
    assert!(e.pode_concluir(&st.asm), "{:?}", st.asm.fileiras[0].avisos);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn ponto_de_referencia_fica_na_aresta() {
    assert_eq!(ponto_da_aresta(&[[0.; 3], [10., 0., 0.]]), Some([5., 0., 0.]));
    // curva: um vértice da malha, não o meio da corda
    assert_eq!(ponto_da_aresta(&[[0.; 3], [1., 2., 0.], [3., 3., 0.]]), Some([1., 2., 0.]));
    assert_eq!(ponto_da_aresta(&[[0.; 3]]), None);
    assert_eq!(perto_do_segmento([5., 3., 0.], [0.; 3], [10., 0., 0.]), [5., 0., 0.]);
}

#[test]
fn estacoes_e_conferencia_no_painel_com_um_desfazer() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (mut st, d) = com_demo("fileira_estacoes");
    let f = st.asm.fileiras[0].clone();
    // linha 1: 20 a 100 em 4 vãos, 100 a 200 em 5, 200 a 280 em 4: 14, dois deles nas nervuras; linha 2: 13
    assert_eq!((f.pontos.len(), f.pontos.iter().filter(|p| p.estacao.is_some()).count()), (27, 2), "{:?}", f.avisos);
    // mesa de z = 92 a 108: os da linha 2 em z = 90 e 110 têm 2 mm até ela, e a ferramenta pede 6,5
    for n in ["Nervura 1", "Nervura 2"] {
        assert!(f.avisos.iter().any(|a| a.erro && a.texto.starts_with(n) && a.texto.contains("ferramenta") && a.pontos.len() == 2), "{:?}", f.avisos);
    }
    let e = st.fileira.take().unwrap();
    assert!(e.pode_concluir(&st.asm), "aviso de prendedor não trava");
    concluir(&mut st, e);
    assert_eq!((furos_da_pele(&mut st, &d), st.undo.len()), (27, 1));
    let feita = st.asm.clone();
    st.asm = st.undo.pop().unwrap();
    st.solve();
    assert_eq!(furos_da_pele(&mut st, &d), 0);
    // refazer
    st.asm = feita;
    st.solve();
    assert_eq!(furos_da_pele(&mut st, &d), 27);
    let _ = std::fs::remove_dir_all(d);
}
