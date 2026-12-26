// SPDX-License-Identifier: LGPL-2.1-or-later
//! Grava um conjunto de saída do desenho numa pasta, de uma vez.

use fenkra_desenho::opcoes::{salvar_com, Opcoes};
use fenkra_desenho::saidas::{listas_csv, nome_limpo, ConjuntoSaida};
use fenkra_desenho::source::Models;
use fenkra_desenho::Drawing;
use std::path::{Path, PathBuf};

#[derive(Default, Debug)]
pub struct Gerado {
    pub arquivos: Vec<String>,
    /// o que não saiu, com o que fazer
    pub falhas: Vec<String>,
}

/// Pasta do conjunto: `saida/<nome>` ao lado do desenho.
pub fn pasta_do_conjunto(desenho: &Path, c: &ConjuntoSaida) -> PathBuf {
    desenho.parent().unwrap_or(Path::new(".")).join("saida").join(nome_limpo(&c.nome))
}

/// Um formato que falha (DWG sem o programa externo, por exemplo) não impede os outros.
pub fn gerar(d: &Drawing, m: &mut Models, desenho: &Path, c: &ConjuntoSaida, sobrescrever: bool) -> Result<Gerado, String> {
    let pasta = pasta_do_conjunto(desenho, c);
    if !sobrescrever && pasta.read_dir().is_ok_and(|mut r| r.next().is_some()) {
        return Err(format!("a pasta {} já tem arquivos; apague-os ou peça para sobrescrever", pasta.display()));
    }
    if !(c.pdf || c.dxf || c.dwg || c.lista) {
        return Err("o conjunto não tem nenhum formato marcado".into());
    }
    std::fs::create_dir_all(&pasta).map_err(|e| e.to_string())?;
    let base = nome_limpo(desenho.file_stem().and_then(|n| n.to_str()).unwrap_or("desenho"));
    let alvo = |ext: &str| pasta.join(format!("{base}.{ext}"));
    let mut g = Gerado::default();
    for (quer, ext) in [(c.pdf, "pdf"), (c.dxf, "dxf")] {
        if quer {
            match salvar_com(d, m, &alvo(ext).to_string_lossy(), &Opcoes::default()) {
                Ok(f) => g.arquivos.extend(f),
                Err(e) => g.falhas.push(format!("{ext}: {e}")),
            }
        }
    }
    if c.dwg {
        match crate::folha::salvar_dwg(d, m, &alvo("dwg"), &Opcoes::default(), Default::default()) {
            Ok(f) => g.arquivos.extend(f),
            Err(e) => g.falhas.push(format!("dwg: {e}")),
        }
    }
    if c.lista {
        let listas = listas_csv(d, m);
        if listas.is_empty() {
            g.falhas.push("lista: o desenho não tem tabela de lista de materiais; insira uma".into());
        }
        for (i, csv) in listas.iter().enumerate() {
            let sufixo = if i == 0 { String::new() } else { format!("_{}", i + 1) };
            let p = pasta.join(format!("{base}_lista{sufixo}.csv"));
            match std::fs::write(&p, format!("\u{feff}{csv}")) {
                Ok(()) => g.arquivos.push(p.to_string_lossy().into_owned()),
                Err(e) => g.falhas.push(format!("lista: {e}")),
            }
        }
    }
    Ok(g)
}
