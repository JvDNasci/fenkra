// SPDX-License-Identifier: LGPL-2.1-or-later
//! `fenkra-cli ia`: a conversa com a pessoa em volta de [`fenkra_cli::ia`]. Ligar e enviar pedem um
//! terminal de verdade: um agente que chama o programa por tubo não passa daqui.

use fenkra_cli::ia::{self, Configuracao};
use fenkra_cli::{ErroApi, Sessao};
use serde_json::{json, Value};
use std::io::{IsTerminal, Write};

fn falha(m: &str) -> ErroApi {
    ErroApi::novo("ia", m)
}

/// Pergunta na saída de erro (a padrão é só do JSON) e lê uma linha.
fn perguntar(p: &str) -> Result<String, ErroApi> {
    if !std::io::stdin().is_terminal() || !std::io::stderr().is_terminal() {
        return Err(falha("isto pede a confirmação de uma pessoa: rode direto no terminal, sem redirecionar entrada ou saída de erro"));
    }
    eprint!("{p}");
    let _ = std::io::stderr().flush();
    let mut r = String::new();
    std::io::stdin().read_line(&mut r).map_err(|e| falha(&e.to_string()))?;
    Ok(r)
}

pub fn rodar(sessao: &mut Sessao, args: &[&str], saida: Option<&str>, sobrescrever: bool) -> Result<Value, ErroApi> {
    let arquivo = Configuracao::arquivo().ok_or_else(|| falha("não achei a pasta de configuração (APPDATA ou HOME)"))?;
    match args {
        ["estado"] => {
            let c = Configuracao::ler(&arquivo)?;
            Ok(json!({ "ligado": c.ligado, "endereco": c.endereco, "modelo": c.modelo, "variavel_da_chave": c.variavel_da_chave, "configuracao": arquivo.display().to_string() }))
        }
        ["desligar"] => {
            Configuracao::default().gravar(&arquivo)?;
            Ok(json!({ "ligado": false }))
        }
        ["ligar", endereco, modelo, resto @ ..] if resto.len() <= 1 => {
            let c = Configuracao { ligado: true, endereco: endereco.to_string(), modelo: modelo.to_string(), variavel_da_chave: resto.first().map(|v| v.to_string()) };
            c.conferir()?;
            let r = perguntar(&format!("Ligar o conector de IA com {endereco} (modelo {modelo})? Cada pedido ainda será mostrado antes de sair. Escreva sim: "))?;
            if !r.trim().eq_ignore_ascii_case("sim") {
                return Err(falha("o conector continua como estava"));
            }
            c.gravar(&arquivo)?;
            Ok(json!({ "ligado": true, "endereco": c.endereco, "modelo": c.modelo }))
        }
        ["pedir", texto, resto @ ..] if resto.len() <= 1 => {
            let destino = saida.ok_or_else(|| ErroApi::argumento("falta --saida proposta.json, onde a proposta fica para revisão"))?;
            let c = Configuracao::ler(&arquivo)?;
            let peca = match resto.first() {
                Some(p) if c.ligado => {
                    sessao.executar("abrir", &json!({ "arquivo": p }))?;
                    Some(sessao.executar("arvore", &json!({}))?.to_string())
                }
                _ => None,
            };
            let envio = ia::preparar(&c, texto, peca.as_deref())?;
            eprintln!("Isto é tudo o que vai ser enviado:\n\n{}", envio.mostrar());
            let confirmado = envio.confirmar(&perguntar("Enviar? Escreva sim: ")?)?;
            let p = ia::enviar(confirmado, &ia::Local)?;
            let conteudo = format!("{:#}\n", p.roteiro);
            sessao.pasta().gravar(destino, &["json"], sobrescrever, |a| std::fs::write(a, &conteudo).map_err(|e| ErroApi::novo("gravacao", e.to_string())))?;
            let comandos: Vec<Value> = p.comandos.iter().map(|(c, a)| json!({ "comando": c, "args": a })).collect();
            Ok(json!({ "experimental": true, "aplicado": false, "proposta": destino, "comandos": comandos, "depois": format!("revise e rode: fenkra-cli roteiro {destino} --saida PECA.fkx") }))
        }
        _ => Err(ErroApi::argumento("use: ia estado | ia ligar ENDERECO MODELO [VARIAVEL_DA_CHAVE] | ia desligar | ia pedir \"TEXTO\" [PECA] --saida proposta.json")),
    }
}
