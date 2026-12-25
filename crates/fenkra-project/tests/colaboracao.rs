// SPDX-License-Identifier: LGPL-2.1-or-later
//! B215: duas pessoas na mesma pasta de projeto não perdem dado.

use fenkra_core::Document;
use fenkra_project::colaboracao::Publicacao;
use fenkra_project::Project;
use std::path::PathBuf;

fn tmp(nome: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("fenkra-colab-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    p
}

fn abrir(raiz: &std::path::Path, quem: &str) -> Project {
    let mut p = Project::open(raiz).unwrap();
    p.autor = quem.into();
    p
}

#[test]
fn duas_pessoas_criando_ao_mesmo_tempo_nao_perdem_documento_nem_repetem_numero() {
    let raiz = tmp("simultaneo");
    Project::create(&raiz, "Equipe").unwrap();
    let fios: Vec<_> = ["ana", "bia"]
        .into_iter()
        .map(|quem| {
            let raiz = raiz.clone();
            std::thread::spawn(move || {
                let mut p = abrir(&raiz, quem);
                for i in 0..10 {
                    p.add_document(Document::new(&format!("{quem}-{i}"))).unwrap();
                }
            })
        })
        .collect();
    for f in fios {
        f.join().unwrap();
    }
    let p = Project::open(&raiz).unwrap();
    assert_eq!(p.index.documents.len(), 20);
    let pns: std::collections::HashSet<_> = p.index.documents.iter().map(|d| d.pn.clone()).collect();
    assert_eq!(pns.len(), 20, "cada documento tem número próprio");
    let _ = std::fs::remove_dir_all(raiz);
}

#[test]
fn quem_parte_de_versao_velha_recebe_conflito_e_nada_e_sobrescrito() {
    let raiz = tmp("conflito");
    let mut ana = Project::create(&raiz, "Equipe").unwrap();
    ana.autor = "ana".into();
    let id = ana.add_document(Document::new("Placa")).unwrap();
    let base = ana.entry(id).unwrap().versions[0].hash.clone();
    let doc = ana.load(id).unwrap();
    let mut bia = abrir(&raiz, "bia");

    let mut da_ana = doc.clone();
    da_ana.props.description = "da ana".into();
    assert!(matches!(ana.publicar(id, &da_ana, &base, "ana").unwrap(), Publicacao::Gravada { .. }));
    // reenviar o mesmo conteúdo (rede caiu antes da resposta) não vira conflito
    assert!(matches!(ana.publicar(id, &da_ana, &base, "ana").unwrap(), Publicacao::SemMudanca { .. }));

    let mut da_bia = doc.clone();
    da_bia.props.description = "da bia".into();
    match bia.publicar(id, &da_bia, &base, "bia").unwrap() {
        Publicacao::Conflito { autor, .. } => assert_eq!(autor, "ana"),
        outro => panic!("esperava conflito, veio {outro:?}"),
    }
    assert_eq!(Project::open(&raiz).unwrap().load(id).unwrap().props.description, "da ana");
    let _ = std::fs::remove_dir_all(raiz);
}

#[test]
fn reserva_impede_o_outro_de_gravar_ate_ser_solta() {
    let raiz = tmp("reserva");
    let mut ana = Project::create(&raiz, "Equipe").unwrap();
    ana.autor = "ana".into();
    let id = ana.add_document(Document::new("Placa")).unwrap();
    ana.reservar(id).unwrap();

    let mut bia = abrir(&raiz, "bia");
    let mut d = bia.load(id).unwrap();
    d.props.description = "da bia".into();
    let erro = bia.save(id, &d, "bia").unwrap_err().to_string();
    assert!(erro.contains("reservado por ana"), "{erro}");
    assert!(bia.reservar(id).is_err());
    assert!(bia.soltar_reserva(id, false).is_err());

    ana.soltar_reserva(id, false).unwrap();
    bia.save(id, &d, "bia").unwrap();
    assert_eq!(Project::open(&raiz).unwrap().load(id).unwrap().props.description, "da bia");
    let _ = std::fs::remove_dir_all(raiz);
}

#[test]
fn gravar_com_indice_velho_nao_apaga_o_que_o_colega_fez() {
    let raiz = tmp("velho");
    let mut ana = Project::create(&raiz, "Equipe").unwrap();
    let mut bia = abrir(&raiz, "bia");
    ana.add_document(Document::new("da ana")).unwrap();
    // operação sem releitura: recusa em vez de regravar o índice antigo por cima
    assert!(bia.save_index().is_err());
    // operação normal relê e acrescenta
    bia.add_document(Document::new("da bia")).unwrap();
    assert_eq!(Project::open(&raiz).unwrap().index.documents.len(), 2);
    let _ = std::fs::remove_dir_all(raiz);
}
