// SPDX-License-Identifier: LGPL-2.1-or-later
//! `fenkra-servidor`: cadastra usuários, serve e faz de cliente. A senha vem da variável
//! `FENKRA_SENHA` ou é digitada; nunca é aceita como argumento (a lista de processos a mostraria).

use fenkra_project::seguro::gravar_atomico;
use fenkra_servidor::cliente::Cliente;
use fenkra_servidor::protocolo::Pedido;
use fenkra_servidor::senha::Custo;
use fenkra_servidor::servidor::{Config, Servidor};
use fenkra_servidor::usuarios::{self, Papel};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const AJUDA: &str = "uso:
  fenkra-servidor usuario <dados> <nome> <leitor|projetista|admin> [projeto,projeto]
  fenkra-servidor servir <dados> [--porta N]
  fenkra-servidor copia <dados> <destino>
  fenkra-servidor cliente <endereco> <usuario> <comando>
    projetos | criar <projeto> | documentos <projeto> | historico <projeto> <id>
    enviar <projeto> <arquivo.fkp> [nota]      baixar <projeto> <id> <arquivo.fkp> [--substituir]
    reservar <projeto> <id> | soltar <projeto> <id> [--forcar] | liberar <projeto> <id> <comentario>
    quem <projeto>                             abrir <projeto> <id> [ramo] | fechar <projeto>";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = rodar(&args) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn senha() -> Result<String, String> {
    if let Ok(s) = std::env::var("FENKRA_SENHA") {
        return Ok(s);
    }
    eprintln!("senha (o que você digitar aparece na tela):");
    let mut s = String::new();
    std::io::stdin().read_line(&mut s).map_err(|e| e.to_string())?;
    Ok(s.trim_end_matches(['\r', '\n']).to_string())
}

fn rodar(args: &[String]) -> Result<(), String> {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a[..] {
        ["usuario", dados, nome, papel, ref resto @ ..] => {
            let papel = Papel::de_texto(papel).ok_or("papel inválido: use leitor, projetista ou admin")?;
            let projetos = resto.first().map(|l| l.split(',').map(|p| p.trim().to_string()).collect());
            usuarios::definir(Path::new(dados), nome, &senha()?, papel, projetos, Custo::default())?;
            println!("usuário {nome} gravado");
            Ok(())
        }
        ["servir", dados, ref resto @ ..] => {
            let mut config = Config::new(dados);
            match resto {
                [] => {}
                ["--porta", n] => config.endereco.set_port(n.parse().map_err(|_| "porta inválida")?),
                _ => return Err(AJUDA.into()),
            }
            let s = Servidor::abrir(config)?;
            println!("servindo em {} (só este computador; pela rede use um túnel)", s.endereco().map_err(|e| e.to_string())?);
            s.servir();
            Ok(())
        }
        ["copia", dados, destino] => {
            let n = fenkra_servidor::copia::copiar(Path::new(dados), Path::new(destino))?;
            println!("{n} arquivos copiados para {destino}");
            Ok(())
        }
        ["cliente", endereco, usuario, ref comando @ ..] if !comando.is_empty() => {
            let mut c = Cliente::conectar(endereco)?;
            c.entrar(usuario, &senha()?)?;
            cliente(&mut c, comando)
        }
        _ => Err(AJUDA.into()),
    }
}

/// Guarda ao lado do arquivo de onde ele veio, para o envio seguinte saber a versão de partida.
fn caminho_base(arquivo: &str) -> PathBuf {
    PathBuf::from(format!("{arquivo}.base"))
}

fn anotar_base(arquivo: &str, projeto: &str, id: &Value, versao: &Value) -> Result<(), String> {
    let j = json!({ "projeto": projeto, "id": id, "versao": versao });
    gravar_atomico(&caminho_base(arquivo), j.to_string().as_bytes()).map_err(|e| e.to_string())
}

fn numero(s: &str) -> Result<u64, String> {
    s.parse().map_err(|_| format!("\"{s}\" não é o número de um documento (veja `documentos`)"))
}

fn estacao() -> String {
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "este computador".into())
}

fn cliente(c: &mut Cliente, comando: &[&str]) -> Result<(), String> {
    let p = |s: &str| s.to_string();
    let resposta = match *comando {
        ["projetos"] => c.pedir(&Pedido::Projetos)?,
        ["criar", projeto] => c.pedir(&Pedido::CriarProjeto { projeto: p(projeto) })?,
        ["documentos", projeto] => c.pedir(&Pedido::Documentos { projeto: p(projeto) })?,
        ["historico", projeto, id] => c.pedir(&Pedido::Historico { projeto: p(projeto), id: numero(id)? })?,
        ["enviar", projeto, arquivo, ref resto @ ..] => {
            let conteudo = std::fs::read_to_string(arquivo).map_err(|e| format!("não consegui ler {arquivo}: {e}"))?;
            let (id, base) = match std::fs::read(caminho_base(arquivo)) {
                Ok(b) => {
                    let v: Value = serde_json::from_slice(&b).map_err(|e| format!("arquivo .base ilegível: {e}"))?;
                    if v["projeto"].as_str() != Some(projeto) {
                        return Err("este arquivo foi baixado de outro projeto".into());
                    }
                    (v["id"].as_u64(), v["versao"].as_str().map(str::to_string))
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (None, None),
                Err(e) => return Err(e.to_string()),
            };
            let nota = if resto.is_empty() { "enviado".to_string() } else { resto.join(" ") };
            let r = c.pedir(&Pedido::Enviar { projeto: p(projeto), id, base, conteudo, nota })?;
            anotar_base(arquivo, projeto, &r["id"], &r["versao"])?;
            r
        }
        ["baixar", projeto, id, arquivo, ref resto @ ..] => {
            if Path::new(arquivo).exists() && resto != ["--substituir"] {
                return Err(format!("{arquivo} já existe; escolha outro nome ou acrescente --substituir"));
            }
            let id = numero(id)?;
            let r = c.pedir(&Pedido::Baixar { projeto: p(projeto), id, versao: None })?;
            let conteudo = r["conteudo"].as_str().ok_or("o servidor não mandou o arquivo")?;
            gravar_atomico(Path::new(arquivo), conteudo.as_bytes()).map_err(|e| e.to_string())?;
            anotar_base(arquivo, projeto, &json!(id), &r["versao"])?;
            json!({ "arquivo": arquivo, "versao": r["versao"] })
        }
        ["reservar", projeto, id] => c.pedir(&Pedido::Reservar { projeto: p(projeto), id: numero(id)? })?,
        ["soltar", projeto, id, ref resto @ ..] => {
            c.pedir(&Pedido::Soltar { projeto: p(projeto), id: numero(id)?, forcar: resto == ["--forcar"] })?
        }
        ["liberar", projeto, id, ref resto @ ..] => {
            c.pedir(&Pedido::Liberar { projeto: p(projeto), id: numero(id)?, comentario: resto.join(" ") })?
        }
        ["quem", projeto] => c.pedir(&Pedido::Presenca { projeto: p(projeto), id: None, estacao: estacao(), ramo: String::new() })?,
        ["abrir", projeto, id, ref resto @ ..] => {
            c.pedir(&Pedido::Presenca { projeto: p(projeto), id: Some(numero(id)?), estacao: estacao(), ramo: resto.join(" ") })?
        }
        ["fechar", projeto] => c.pedir(&Pedido::SairPresenca { projeto: p(projeto), estacao: estacao() })?,
        _ => return Err(AJUDA.into()),
    };
    println!("{}", serde_json::to_string_pretty(&resposta).map_err(|e| e.to_string())?);
    Ok(())
}
