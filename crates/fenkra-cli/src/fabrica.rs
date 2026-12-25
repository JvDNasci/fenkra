// SPDX-License-Identifier: LGPL-2.1-or-later
//! `pacote_fabrica` (B612): o mesmo pacote de fábrica do aplicativo, sem janela. A origem é o projeto
//! da pasta, a montagem em edição ou a peça aberta; a geração é de [`fenkra_pacote::fabrica`].

use crate::pasta::Pasta;
use crate::ErroApi;
use fenkra_core::trabalho::Controle;
use fenkra_core::Document;
use fenkra_montagem::bom::{bom, BomLevel};
use fenkra_montagem::Assembly;
use fenkra_pacote::fabrica::{conferir, de_documentos, do_projeto, exige_confirmacao, gerar, OpcoesFabrica, Origem, PecaFabrica, Pendencia};
use serde_json::{json, Value};
use std::path::Path;

const EXTENSOES: [&str; 7] = ["zip", "pdf", "step", "dxf", "nc1", "csv", "json"];

/// Peças da montagem em edição, com as quantidades somadas.
pub(crate) fn da_montagem(pasta: &Pasta, asm: &Assembly) -> Result<Origem, ErroApi> {
    let raiz = pasta.raiz();
    let mut pecas = vec![];
    for l in bom(asm, Some(raiz), BomLevel::Pecas) {
        let relativo = l.path.strip_prefix(raiz).unwrap_or(&l.path).to_string_lossy().replace('\\', "/");
        let texto = pasta.ler_texto(&relativo, &["fkp"])?;
        let mut doc = Document::from_json(&texto).map_err(|e| ErroApi::novo("leitura", format!("'{relativo}': {e}")))?;
        if !l.config.is_empty() {
            doc = doc.com_configuracao(&l.config).map_err(|e| ErroApi::novo("leitura", format!("'{relativo}': {e}")))?;
        }
        let mut p = PecaFabrica::solta(doc, l.qty as usize);
        p.nome = l.name.clone();
        pecas.push(p);
    }
    if pecas.is_empty() {
        return Err(ErroApi::novo("sem_montagem", "a montagem não tem peças"));
    }
    Ok(de_documentos(&asm.name, pecas))
}

pub(crate) fn do_projeto_da_pasta(pasta: &Pasta, so_liberadas: bool) -> Result<Origem, ErroApi> {
    let p = fenkra_project::Project::open(pasta.raiz()).map_err(|e| ErroApi::novo("projeto", format!("a pasta não é um projeto do Fenkra ({e}); abra uma peça com `abrir` ou monte uma montagem")))?;
    do_projeto(&p, so_liberadas).map_err(|e| ErroApi::novo("projeto", e))
}

fn lista(l: &[Pendencia]) -> Value {
    json!(l.iter().map(|p| json!({ "grau": format!("{:?}", p.grau).to_lowercase(), "peca": p.peca, "motivo": p.motivo, "detalhe": p.detalhe })).collect::<Vec<_>>())
}

pub(crate) fn pacote(pasta: &Pasta, origem: &Origem, args: &Value) -> Result<Value, ErroApi> {
    let saida = args["saida"].as_str().ok_or_else(|| ErroApi::argumento("falta o texto `saida` (um .zip ou o nome de uma pasta)"))?.trim_end_matches(['/', '\\']).to_string();
    let sobrescrever = args["sobrescrever"].as_bool().unwrap_or(false);
    let mut o = OpcoesFabrica::default();
    if let Some(r) = args["regra"].as_str() {
        o.regra = r.to_string();
    }
    let ctl = Controle::novo();
    if !args["gerar_com_faltas"].as_bool().unwrap_or(false) {
        let l = conferir(origem, &o, &ctl).unwrap_or_default();
        if exige_confirmacao(&l) {
            return Ok(json!({ "gerado": false, "pendencias": lista(&l), "proximo": "complete os dados ou repita com gerar_com_faltas=true" }));
        }
    }
    let p = gerar(origem, &o, &ctl).map_err(|e| ErroApi::novo("pacote", e))?;
    let zip = Path::new(&saida).extension().is_some_and(|x| x.eq_ignore_ascii_case("zip"));
    let gravacao = |e: std::io::Error| ErroApi::novo("gravacao", e.to_string());
    let arquivos: Vec<String> = p.arquivos.iter().map(|(n, _)| n.clone()).collect();
    if zip {
        let bytes = fenkra_project::pacote::escrever_zip(&p.arquivos).map_err(|e| ErroApi::novo("gravacao", e))?;
        pasta.gravar(&saida, &EXTENSOES, sobrescrever, |f| std::fs::write(f, &bytes).map_err(gravacao))?;
    } else {
        // confere todos antes de gravar o primeiro: nada fica pela metade
        if !sobrescrever {
            if let Some(n) = arquivos.iter().find(|n| pasta.para_ler(&format!("{saida}/{n}"), &EXTENSOES).is_ok()) {
                return Err(ErroApi::novo("ja_existe", format!("'{saida}/{n}' já existe; peça `sobrescrever` para trocar")));
            }
        }
        for (n, b) in &p.arquivos {
            pasta.gravar(&format!("{saida}/{n}"), &EXTENSOES, sobrescrever, |f| std::fs::write(f, b).map_err(gravacao))?;
        }
    }
    Ok(json!({ "gerado": true, "saida": saida.replace('\\', "/"), "arquivos": arquivos, "pendencias": lista(&p.pendencias) }))
}
