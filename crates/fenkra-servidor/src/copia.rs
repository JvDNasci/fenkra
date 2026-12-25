// SPDX-License-Identifier: LGPL-2.1-or-later
//! Cópia de segurança e mudança de lugar (B593): copia a pasta de dados com cada projeto travado,
//! então pode rodar com o servidor ligado sem pegar um projeto pela metade. Voltar uma cópia ou
//! trocar de computador é servir a partir da pasta copiada.

use crate::servidor::PASTA_PROJETOS;
use fenkra_project::trava::{Trava, ARQUIVO_TRAVA};
use std::path::Path;

/// Copia `dados` para `destino` (que precisa estar vazio ou não existir). Devolve o total de arquivos.
pub fn copiar(dados: &Path, destino: &Path) -> Result<usize, String> {
    if !dados.join(PASTA_PROJETOS).is_dir() {
        return Err(format!("{} não é uma pasta de dados do servidor (falta a subpasta {PASTA_PROJETOS})", dados.display()));
    }
    if std::fs::read_dir(destino).is_ok_and(|mut d| d.next().is_some()) {
        return Err("o destino já tem arquivos; escolha uma pasta vazia para não misturar cópias".into());
    }
    let erro = |e: std::io::Error| format!("a cópia falhou: {e}");
    std::fs::create_dir_all(destino).map_err(erro)?;
    let de = dados.canonicalize().map_err(erro)?;
    let para = destino.canonicalize().map_err(erro)?;
    if para.starts_with(&de) {
        return Err("o destino não pode ficar dentro da própria pasta de dados".into());
    }
    let mut total = 0;
    let _geral = Trava::obter(&de).map_err(erro)?;
    for item in std::fs::read_dir(&de).map_err(erro)? {
        let item = item.map_err(erro)?;
        if item.file_name() != PASTA_PROJETOS {
            total += copiar_item(&item.path(), &para.join(item.file_name())).map_err(erro)?;
        }
    }
    std::fs::create_dir_all(para.join(PASTA_PROJETOS)).map_err(erro)?;
    for projeto in std::fs::read_dir(de.join(PASTA_PROJETOS)).map_err(erro)? {
        let projeto = projeto.map_err(erro)?;
        if projeto.path().is_dir() {
            let _t = Trava::obter(&projeto.path()).map_err(erro)?;
            total += copiar_item(&projeto.path(), &para.join(PASTA_PROJETOS).join(projeto.file_name())).map_err(erro)?;
        }
    }
    Ok(total)
}

/// Arquivo ou pasta. Atalhos (links) não são seguidos: poderiam levar para fora da pasta.
fn copiar_item(de: &Path, para: &Path) -> std::io::Result<usize> {
    let tipo = std::fs::symlink_metadata(de)?.file_type();
    if tipo.is_symlink() || de.file_name().is_some_and(|n| n == ARQUIVO_TRAVA) || de.extension().is_some_and(|x| x == "tmp") {
        return Ok(0);
    }
    if tipo.is_dir() {
        std::fs::create_dir_all(para)?;
        let mut total = 0;
        for item in std::fs::read_dir(de)? {
            let item = item?;
            total += copiar_item(&item.path(), &para.join(item.file_name()))?;
        }
        Ok(total)
    } else {
        std::fs::copy(de, para)?;
        Ok(1)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use fenkra_core::Document;
    use fenkra_project::Project;

    #[test]
    fn a_copia_abre_com_o_historico_inteiro() {
        let base = std::env::temp_dir().join(format!("fenkra-copia-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dados = base.join("dados");
        std::fs::create_dir_all(dados.join(PASTA_PROJETOS)).unwrap();
        let mut p = Project::create(&dados.join(PASTA_PROJETOS).join("Kart"), "Kart").unwrap();
        let mut d = Document::new("Eixo");
        let id = p.add_document(d.clone()).unwrap();
        d = p.load(id).unwrap();
        d.props.description = "segunda".into();
        p.save(id, &d, "n").unwrap();

        assert!(copiar(&dados, &dados.join("dentro")).is_err());
        std::fs::remove_dir_all(dados.join("dentro")).unwrap();
        let destino = base.join("copia");
        assert!(copiar(&dados, &destino).unwrap() > 0);
        let c = Project::open(&destino.join(PASTA_PROJETOS).join("Kart")).unwrap();
        assert_eq!(c.entry(id).unwrap().versions.len(), 2);
        assert_eq!(c.load(id).unwrap().props.description, "segunda");
        assert!(copiar(&dados, &destino).is_err(), "destino com arquivos é recusado");
        let _ = std::fs::remove_dir_all(base);
    }
}
