// SPDX-License-Identifier: LGPL-2.1-or-later
//! Família em lote: um arquivo por configuração da tabela da peça.

use fenkra_core::Document;
use fenkra_desenho::saidas::nome_limpo;
use std::path::Path;

/// `familia <peça.fkp> <pasta de saída> [step|stl]`. Devolve os arquivos gravados e as
/// configurações que falharam; nada é gravado se o pedido estiver errado.
pub fn gerar(peca: &Path, saida: &Path, ext: &str, sobrescrever: bool) -> Result<(Vec<String>, Vec<String>), String> {
    let texto = std::fs::read_to_string(peca).map_err(|e| format!("não abriu {}: {e}", peca.display()))?;
    let doc = Document::from_json(&texto).map_err(|e| e.to_string())?.na_pasta(peca);
    let base = nome_limpo(peca.file_stem().and_then(|n| n.to_str()).unwrap_or("peca"));
    let nomes = doc.tabela.nomes();
    if nomes.is_empty() {
        return Err("a peça não tem tabela de configurações; crie uma e salve".into());
    }
    let ext = ext.to_ascii_lowercase();
    fenkra_solidos::FormatoExport::do_caminho(&format!("x.{ext}"))?;
    let alvos: Vec<_> = nomes.iter().map(|n| saida.join(format!("{base}_{}.{ext}", nome_limpo(n)))).collect();
    let mut vistos = std::collections::HashSet::new();
    if let Some(a) = alvos.iter().find(|a| !vistos.insert(a.to_string_lossy().to_lowercase())) {
        return Err(format!("duas configurações dariam o mesmo arquivo {}; mude um dos nomes", a.display()));
    }
    if let Some(a) = alvos.iter().find(|a| !sobrescrever && a.exists()) {
        return Err(format!("{} já existe; use --sobrescrever", a.display()));
    }
    std::fs::create_dir_all(saida).map_err(|e| e.to_string())?;
    let (mut feitos, mut falhas) = (vec![], vec![]);
    for (nome, alvo) in nomes.iter().zip(alvos) {
        let feito = doc.com_configuracao(nome).map_err(|e| e.to_string()).and_then(|d| fenkra_solidos::export(&d, None, &alvo.to_string_lossy()));
        match feito {
            Ok(()) => feitos.push(alvo.to_string_lossy().into_owned()),
            Err(e) => falhas.push(format!("{nome}: {e}")),
        }
    }
    Ok((feitos, falhas))
}
