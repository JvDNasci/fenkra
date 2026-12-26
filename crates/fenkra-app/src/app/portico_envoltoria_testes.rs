// SPDX-License-Identifier: LGPL-2.1-or-later
//! B636: a envoltória da tela é a da linha de comando; campo vazio não vira zero calado; o rodapé não
//! recebe a carga do travessão.

use crate::st_envoltoria_ui::{calcular, campos_da_demo, caso_da_tela, documento_da_demo, valor, Campos};
use fenkra_core::{Document, Id};
use fenkra_solidos::st_envoltoria::{recusa_no_travessao, sugestao};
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
