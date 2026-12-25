// SPDX-License-Identifier: LGPL-2.1-or-later
//! `visualizar`: gera o pacote de visualização `.fkv` (e, se pedido, a página autocontida) de uma
//! peça, montagem ou desenho. O formato está em `docs/formatos/pacote-visualizacao.md`.
//!
//! Quando a pasta tem `.visualizacao.json` com a chave `cliente`, a saída é a **para o cliente**
//! (B604): capa com quem envia, sem avisos nem caminhos, e, com `"simplificada": true` ou
//! `--decimar`, só a casca externa.

use crate::pasta::Pasta;
use crate::ErroApi;
use fenkra_pacote::cliente::{self, Capa};
use fenkra_pacote::{de_arquivo, pagina_html, Opcoes, Pacote};
use fenkra_project::visualizacao::{OpcoesVisualizacao, ARQUIVO_OPCOES};
use serde_json::{json, Value};

pub struct Pedido<'a> {
    pub arquivo: &'a str,
    pub saida: &'a str,
    pub html: Option<&'a str>,
    /// fração dos triângulos que fica; liga também a retirada dos pontos de captura exatos
    pub decimar: Option<f64>,
    /// malhas pela extensão `EXT_meshopt_compression`: menor, mas pede leitor com a extensão
    pub compactar: bool,
    pub sobrescrever: bool,
}

/// Opções da pasta. Sem o arquivo, nada muda; arquivo errado é erro, para a capa não sumir calada.
fn opcoes_da_pasta(pasta: &Pasta) -> Result<OpcoesVisualizacao, ErroApi> {
    match pasta.ler_texto(ARQUIVO_OPCOES, &["json"]) {
        Ok(t) => serde_json::from_str(&t).map_err(|e| ErroApi::novo("formato", format!("{ARQUIVO_OPCOES}: {e}"))),
        Err(e) if e.codigo == "leitura" => Ok(OpcoesVisualizacao::default()),
        Err(e) => Err(e),
    }
}

/// O pacote para o cliente: capa lida da pasta, desenhos juntados e o que é interno retirado.
fn para_o_cliente(pasta: &Pasta, o: &OpcoesVisualizacao, pacote: &Pacote, simplificado: bool, opc: &Opcoes) -> Result<Option<(Pacote, Capa)>, ErroApi> {
    let Some(c) = &o.cliente else { return Ok(None) };
    let logotipo = if c.logotipo.is_empty() {
        None
    } else {
        let p = pasta.para_ler(&c.logotipo, &["png", "jpg", "jpeg", "svg", "webp"])?;
        Some(std::fs::read(p).map_err(|e| ErroApi::novo("leitura", format!("logotipo: {e}")))?)
    };
    let capa = Capa { remetente: c.remetente.clone(), titulo: c.titulo.clone(), mensagem: c.mensagem.clone(), fundo: c.fundo.clone(), logotipo };
    let mut inteiro = pacote.clone();
    if !simplificado {
        for d in &c.desenhos {
            let caminho = pasta.para_ler(d, &["fkd"])?;
            let folhas = de_arquivo(&caminho, opc).map_err(|e| ErroApi::novo("leitura", e))?;
            cliente::anexar_desenho(&mut inteiro, &folhas).map_err(|e| ErroApi::novo("formato", e))?;
        }
    }
    let r = cliente::preparar(&inteiro, &capa, simplificado).map_err(|e| ErroApi::novo("formato", e))?;
    Ok(Some((r, capa)))
}

pub fn visualizar(pasta: &Pasta, p: &Pedido) -> Result<Value, ErroApi> {
    if let Some(f) = p.decimar {
        if !(0.01..=1.0).contains(&f) {
            return Err(ErroApi::argumento("--decimar vai de 0,01 a 1 (fração dos triângulos que fica)"));
        }
    }
    let caminho = pasta.para_ler(p.arquivo, &["fkp", "fka", "fkd"])?;
    let o = opcoes_da_pasta(pasta)?;
    let simplificado = o.cliente.is_some() && (o.simplificada || p.decimar.is_some());
    // a análise de interferências é interna: na saída para o cliente nem chega a ser calculada
    let opc = Opcoes { decimar: p.decimar, capturas: p.decimar.is_none() && !simplificado, compactar: p.compactar, analise: o.cliente.is_none(), ..Default::default() };
    let pacote = de_arquivo(&caminho, &opc).map_err(|e| ErroApi::novo("leitura", e))?;
    // o que ficou de fora é avisado a quem envia, nunca a quem recebe
    let avisos = pacote.avisos();
    let cliente = para_o_cliente(pasta, &o, &pacote, simplificado, &opc)?;
    let pacote = cliente.as_ref().map_or(&pacote, |c| &c.0);
    pacote.validar().map_err(|e| ErroApi::novo("formato", e))?;
    let bytes = pacote.bytes().map_err(|e| ErroApi::novo("gravacao", e))?;
    // a página é montada antes de gravar: logotipo ruim não deixa metade da saída na pasta
    let pagina = match (p.html, &cliente) {
        (None, _) => None,
        (Some(_), Some((pac, capa))) => Some(cliente::pagina(pac, capa, simplificado).map_err(|e| ErroApi::argumento(e))?),
        (Some(_), None) => Some(pagina_html(Some(&bytes))),
    };
    let gravado = pasta.gravar(p.saida, &["fkv"], p.sobrescrever, |tmp| std::fs::write(tmp, &bytes).map_err(|e| ErroApi::novo("gravacao", e.to_string())))?;
    let mut r = json!({
        "saida": gravado.file_name().map(|n| n.to_string_lossy().to_string()),
        "bytes": bytes.len(),
        "tipo": pacote.manifesto["tipo"],
        "versao_do_formato": fenkra_pacote::VERSAO,
        "estatisticas": pacote.manifesto["estatisticas"],
    });
    if cliente.is_some() {
        r["cliente"] = json!(true);
        r["simplificado"] = json!(simplificado);
        r["avisos"] = json!(avisos);
    }
    if let (Some(h), Some(pagina)) = (p.html, pagina) {
        let g = pasta.gravar(h, &["html", "htm"], p.sobrescrever, |tmp| std::fs::write(tmp, &pagina).map_err(|e| ErroApi::novo("gravacao", e.to_string())))?;
        r["html"] = json!(g.file_name().map(|n| n.to_string_lossy().to_string()));
        r["html_bytes"] = json!(pagina.len());
    }
    Ok(r)
}
