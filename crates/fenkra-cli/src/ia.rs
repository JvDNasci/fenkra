// SPDX-License-Identifier: LGPL-2.1-or-later
//! Conector de IA (B307, ADR 0145). **Experimental.** A pessoa liga, vê o que vai ser enviado, confirma,
//! e recebe um roteiro para revisar. Nada é aplicado aqui, e nada sai com o conector desligado.
//!
//! Não é comando da sessão nem ferramenta do MCP: só o terminal chega aqui, para que um agente não o
//! ligue. Por ora só fala com um servidor na própria máquina: endereço de fora pede TLS, que este crate
//! não tem, e mandar a chave em texto aberto não é opção.

use crate::sessao::roteiro;
use crate::{ErroApi, COMANDOS_DE_MODELO};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

const MAX_RESPOSTA: u64 = 8 << 20;
/// peça maior que isto não vai junto: o pedido ficaria impossível de conferir
const MAX_PECA: usize = 200_000;

fn falha(m: impl Into<String>) -> ErroApi {
    ErroApi::novo("ia", m)
}

/// O que fica gravado. Guarda o nome da variável de ambiente, nunca a chave.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Configuracao {
    pub ligado: bool,
    pub endereco: String,
    pub modelo: String,
    pub variavel_da_chave: Option<String>,
}

impl Configuracao {
    /// `%APPDATA%/Fenkra/ia.json`: é da pessoa, não do projeto, para um projeto baixado não ligar nada.
    pub fn arquivo() -> Option<PathBuf> {
        std::env::var_os("APPDATA").or_else(|| std::env::var_os("HOME")).map(|a| PathBuf::from(a).join("Fenkra").join("ia.json"))
    }

    /// Sem arquivo, o conector está desligado. Arquivo estragado é erro, e não configuração vazia.
    pub fn ler(arquivo: &Path) -> Result<Configuracao, ErroApi> {
        let t = match std::fs::read_to_string(arquivo) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Configuracao::default()),
            Err(e) => return Err(falha(format!("não foi possível ler {}: {e}", arquivo.display()))),
        };
        let v: Value = serde_json::from_str(&t).map_err(|e| falha(format!("{} não é JSON: {e}", arquivo.display())))?;
        let texto = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        let c = Configuracao { ligado: v["ligado"].as_bool().unwrap_or(false), endereco: texto("endereco"), modelo: texto("modelo"), variavel_da_chave: v["variavel_da_chave"].as_str().map(str::to_string) };
        if c.ligado {
            c.conferir()?;
        }
        Ok(c)
    }

    pub fn conferir(&self) -> Result<(), ErroApi> {
        Endereco::ler(&self.endereco)?;
        if self.modelo.trim().is_empty() {
            return Err(falha("falta o nome do modelo"));
        }
        if let Some(v) = &self.variavel_da_chave {
            // quem cola a chave no lugar do nome não pode vê-la gravada nem repetida na mensagem
            if v.is_empty() || v.len() > 64 || !v.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') {
                return Err(falha("diga o nome da variável de ambiente que tem a chave, em maiúsculas (por exemplo MINHA_CHAVE), e não a chave"));
            }
        }
        Ok(())
    }

    pub fn gravar(&self, arquivo: &Path) -> Result<(), ErroApi> {
        if self.ligado {
            self.conferir()?;
        }
        let v = json!({ "ligado": self.ligado, "endereco": self.endereco, "modelo": self.modelo, "variavel_da_chave": self.variavel_da_chave });
        let erro = |e: std::io::Error| falha(format!("não foi possível gravar {}: {e}", arquivo.display()));
        if let Some(p) = arquivo.parent() {
            std::fs::create_dir_all(p).map_err(erro)?;
        }
        std::fs::write(arquivo, format!("{v:#}\n")).map_err(erro)
    }
}

/// A chave só existe na memória, e não tem como ser impressa por engano.
pub struct Chave(String);

impl std::fmt::Debug for Chave {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Chave(…)")
    }
}

impl Chave {
    pub fn nova(valor: &str) -> Result<Chave, ErroApi> {
        // quebra de linha na chave abriria um cabeçalho a mais no pedido
        if valor.is_empty() || !valor.chars().all(|c| c.is_ascii_graphic()) {
            return Err(falha("a chave está vazia ou tem espaço ou caractere inválido"));
        }
        Ok(Chave(valor.to_string()))
    }

    fn do_ambiente(variavel: &str) -> Result<Chave, ErroApi> {
        Chave::nova(&std::env::var(variavel).map_err(|_| falha(format!("a variável de ambiente {variavel} não existe nesta sessão do terminal")))?)
    }

    fn esconder(&self, t: &str) -> String {
        t.replace(&self.0, "…")
    }
}

/// `http://` na própria máquina.
#[derive(Clone, Debug, PartialEq)]
pub struct Endereco {
    ip: IpAddr,
    porta: u16,
    caminho: String,
}

impl Endereco {
    pub fn ler(t: &str) -> Result<Endereco, ErroApi> {
        if t.starts_with("https://") {
            return Err(falha("endereço de fora (https) ainda não é aceito: esta versão só fala com um servidor na própria máquina, como http://127.0.0.1:8080/v1/chat/completions"));
        }
        let ruim = || falha("o endereço é http://127.0.0.1:PORTA/caminho, de um servidor na própria máquina");
        let resto = t.strip_prefix("http://").ok_or_else(ruim)?;
        let (servidor, caminho) = resto.find('/').map_or((resto, "/"), |i| resto.split_at(i));
        if !caminho.chars().all(|c| c.is_ascii_graphic()) {
            return Err(ruim());
        }
        let (nome, porta) = match servidor.rsplit_once(':') {
            Some((n, p)) if !p.ends_with(']') => (n, p.parse::<u16>().map_err(|_| ruim())?),
            _ => (servidor, 80),
        };
        // o nome não é resolvido: um arquivo hosts mudado levaria "localhost" para fora
        let ip = match nome {
            "127.0.0.1" | "localhost" => IpAddr::V4(Ipv4Addr::LOCALHOST),
            "[::1]" => IpAddr::V6(Ipv6Addr::LOCALHOST),
            _ => return Err(ruim()),
        };
        Ok(Endereco { ip, porta, caminho: caminho.to_string() })
    }
}

impl std::fmt::Display for Endereco {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "http://{}{}", SocketAddr::new(self.ip, self.porta), self.caminho)
    }
}

/// Instruções que acompanham todo pedido: a linguagem e os comandos que existem.
fn instrucoes() -> String {
    let mut t = String::from(
        "Você propõe comandos para o Fenkra, um CAD 3D paramétrico. Medidas em mm e graus.\n\
         Responda só com um JSON no formato de roteiro, sem texto em volta:\n\
         {\"formato\":\"fenkra-roteiro\",\"format_version\":1,\"nome\":\"...\",\"parametros\":{\"n\":4},\"passos\":[...]}\n\
         Passos: {\"comando\":\"...\",\"args\":{...}}, {\"repetir\":\"n\",\"indice\":\"i\",\"passos\":[...]}, \
         {\"se\":{\"a\":\"i\",\"op\":\"<\",\"b\":3},\"entao\":[...],\"senao\":[...]} e {\"definir\":{\"x\":\"i*10\"}}. \
         Em args, ${conta} vira número.\n\
         Use definir_parametro para as medidas principais, para a peça continuar editável, e não grave arquivos.\n\
         Comandos (nome: o que faz | campos | exemplo de args):\n",
    );
    for (nome, faz, campos, exemplo, _) in crate::ajuda::AJUDAS.iter().filter(|l| COMANDOS_DE_MODELO.contains(&l.0) && l.0 != "desfazer") {
        t += &format!("- {nome}: {faz} | {campos} | {exemplo}\n");
    }
    t
}

/// Um pedido montado e ainda não enviado. Só vira [`Confirmado`] pela resposta da pessoa.
#[derive(Debug)]
pub struct Envio {
    destino: Endereco,
    corpo: Value,
    variavel_da_chave: Option<String>,
}

/// Monta o pedido, sem enviar. `peca` é o texto `.fkx` que a pessoa escolheu mandar junto.
pub fn preparar(c: &Configuracao, pedido: &str, peca: Option<&str>) -> Result<Envio, ErroApi> {
    if !c.ligado {
        return Err(falha("o conector de IA está desligado; ligue com `fenkra-cli ia ligar ENDERECO MODELO`"));
    }
    c.conferir()?;
    if pedido.trim().is_empty() {
        return Err(falha("escreva o que você quer"));
    }
    let mut usuario = pedido.trim().to_string();
    if let Some(p) = peca {
        if p.len() > MAX_PECA {
            return Err(falha("a peça é grande demais para ir junto; peça sem ela, descrevendo o que importa"));
        }
        usuario += &format!("\n\nPeça aberta, no formato .fkx:\n{p}");
    }
    let corpo = json!({ "model": c.modelo, "stream": false, "messages": [{ "role": "system", "content": instrucoes() }, { "role": "user", "content": usuario }] });
    Ok(Envio { destino: Endereco::ler(&c.endereco)?, corpo, variavel_da_chave: c.variavel_da_chave.clone() })
}

impl Envio {
    /// Tudo o que vai sair, como vai sair.
    pub fn mostrar(&self) -> String {
        let mut t = format!("Destino: {}\nModelo: {}\n", self.destino, self.corpo["model"].as_str().unwrap_or_default());
        t += &match &self.variavel_da_chave {
            Some(v) => format!("Chave: a da variável de ambiente {v}\n"),
            None => "Chave: nenhuma\n".to_string(),
        };
        for m in self.corpo["messages"].as_array().into_iter().flatten() {
            t += &format!("\n--- {} ---\n{}\n", if m["role"] == "system" { "instruções" } else { "pedido" }, m["content"].as_str().unwrap_or_default());
        }
        t
    }

    /// Só "sim" confirma: enter, "s" ou qualquer outra coisa não envia.
    pub fn confirmar(self, resposta: &str) -> Result<Confirmado, ErroApi> {
        if resposta.trim().eq_ignore_ascii_case("sim") {
            Ok(Confirmado(self))
        } else {
            Err(falha("nada foi enviado"))
        }
    }
}

#[derive(Debug)]
pub struct Confirmado(Envio);

/// Quem leva o pedido. O teste usa um de mentira.
pub trait Transporte {
    fn postar(&self, destino: &Endereco, corpo: &str, chave: Option<&Chave>) -> Result<String, ErroApi>;
}

/// Envia o que foi confirmado e devolve o roteiro proposto, já conferido e simulado. Não aplica.
pub fn enviar(c: Confirmado, t: &dyn Transporte) -> Result<Proposta, ErroApi> {
    let chave = c.0.variavel_da_chave.as_deref().map(Chave::do_ambiente).transpose()?;
    let resposta = t.postar(&c.0.destino, &c.0.corpo.to_string(), chave.as_ref()).map_err(|e| match &chave {
        // servidor que devolve o cabeçalho na mensagem de erro não pode levar a chave para a tela
        Some(k) => falha(k.esconder(&e.mensagem)),
        None => e,
    })?;
    ler_proposta(&resposta)
}

/// Roteiro proposto e os comandos que sairiam dele.
#[derive(Debug)]
pub struct Proposta {
    pub roteiro: Value,
    pub comandos: Vec<(String, Value)>,
}

fn ler_proposta(resposta: &str) -> Result<Proposta, ErroApi> {
    let v: Value = serde_json::from_str(resposta).map_err(|_| falha("o servidor não respondeu em JSON; confira o endereço"))?;
    let texto = v
        .pointer("/choices/0/message/content")
        .or_else(|| v.pointer("/message/content"))
        .and_then(Value::as_str)
        .ok_or_else(|| falha("a resposta não traz o texto do modelo onde se esperava (choices[0].message.content)"))?;
    // modelo costuma cercar o JSON com ``` ou uma frase
    let json = match (texto.find('{'), texto.rfind('}')) {
        (Some(i), Some(f)) if i < f => &texto[i..=f],
        _ => return Err(falha("o modelo não devolveu um roteiro; tente descrever de outro jeito")),
    };
    let roteiro = roteiro::ler(json).map_err(|e| falha(format!("o modelo devolveu um roteiro que não se lê: {}", e.mensagem)))?;
    let (comandos, _) = roteiro::expandir(&roteiro, &Value::Null).map_err(|e| falha(format!("o modelo devolveu um roteiro inválido: {}", e.mensagem)))?;
    Ok(Proposta { roteiro, comandos })
}

/// HTTP simples, só para a própria máquina ([`Endereco`] não representa outra).
pub struct Local;

impl Transporte for Local {
    fn postar(&self, destino: &Endereco, corpo: &str, chave: Option<&Chave>) -> Result<String, ErroApi> {
        let alvo = SocketAddr::new(destino.ip, destino.porta);
        let erro = |e: std::io::Error| falha(format!("sem resposta de {destino}: {e}"));
        let mut s = TcpStream::connect_timeout(&alvo, Duration::from_secs(5)).map_err(erro)?;
        s.set_read_timeout(Some(Duration::from_secs(600))).map_err(erro)?;
        s.set_write_timeout(Some(Duration::from_secs(30))).map_err(erro)?;
        // HTTP/1.0 e conexão fechada no fim: a resposta vem inteira, sem pedaços
        let mut pedido = format!("POST {} HTTP/1.0\r\nHost: {alvo}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n", destino.caminho, corpo.len());
        if let Some(k) = chave {
            pedido += &format!("Authorization: Bearer {}\r\n", k.0);
        }
        pedido += "\r\n";
        s.write_all(pedido.as_bytes()).and_then(|()| s.write_all(corpo.as_bytes())).map_err(erro)?;
        let mut bruto = vec![];
        s.take(MAX_RESPOSTA + 1).read_to_end(&mut bruto).map_err(erro)?;
        if bruto.len() as u64 > MAX_RESPOSTA {
            return Err(falha("a resposta passa de 8 MB"));
        }
        resposta_http(&String::from_utf8_lossy(&bruto))
    }
}

fn resposta_http(t: &str) -> Result<String, ErroApi> {
    let (cabeca, corpo) = t.split_once("\r\n\r\n").ok_or_else(|| falha("a resposta não é HTTP; confira a porta"))?;
    let mut linhas = cabeca.lines();
    let estado = linhas.next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or_default();
    if estado != "200" {
        let trecho: String = corpo.chars().take(300).collect();
        return Err(falha(format!("o servidor recusou o pedido (código {estado}): {trecho}")));
    }
    if linhas.any(|l| l.to_ascii_lowercase().starts_with("transfer-encoding:")) {
        return Err(falha("o servidor respondeu em pedaços (transfer-encoding), que este conector não lê"));
    }
    Ok(corpo.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct DeMentira {
        resposta: Result<String, String>,
        vistos: RefCell<Vec<String>>,
    }

    impl Transporte for DeMentira {
        fn postar(&self, _: &Endereco, corpo: &str, _: Option<&Chave>) -> Result<String, ErroApi> {
            self.vistos.borrow_mut().push(corpo.to_string());
            self.resposta.clone().map_err(falha)
        }
    }

    fn servidor(conteudo: &str) -> DeMentira {
        DeMentira { resposta: Ok(json!({ "choices": [{ "message": { "content": conteudo } }] }).to_string()), vistos: RefCell::default() }
    }

    fn ligada() -> Configuracao {
        Configuracao { ligado: true, endereco: "http://127.0.0.1:8080/v1/chat/completions".into(), modelo: "local".into(), variavel_da_chave: None }
    }

    #[test]
    fn nasce_desligado_e_so_envia_o_que_foi_mostrado_e_confirmado() {
        let sem_arquivo = Configuracao::ler(Path::new("nao/existe/ia.json")).unwrap();
        assert!(!sem_arquivo.ligado);
        assert!(preparar(&sem_arquivo, "uma placa", None).unwrap_err().mensagem.contains("desligado"));

        let roteiro = r#"{"formato":"fenkra-roteiro","format_version":1,"passos":[{"comando":"nova_peca","args":{"nome":"Placa"}}]}"#;
        let t = servidor(&format!("Segue:\n```json\n{roteiro}\n```"));
        for nao in ["", "s", "não", "simm"] {
            assert!(preparar(&ligada(), "uma placa", None).unwrap().confirmar(nao).is_err());
        }
        assert!(t.vistos.borrow().is_empty());
        let e = preparar(&ligada(), "uma placa", Some("CONTEUDO DA PECA")).unwrap();
        let mostrado = e.mostrar();
        assert!(mostrado.contains("uma placa") && mostrado.contains("CONTEUDO DA PECA") && mostrado.contains("127.0.0.1:8080"));
        let p = enviar(e.confirmar("sim").unwrap(), &t).unwrap();
        assert_eq!(p.comandos, [("nova_peca".to_string(), json!({ "nome": "Placa" }))]);
        // o que saiu é o que foi mostrado, e nada mais
        let corpo: Value = serde_json::from_str(&t.vistos.borrow()[0]).unwrap();
        assert_eq!(corpo["messages"].as_array().unwrap().len(), 2);
        for m in corpo["messages"].as_array().unwrap() {
            assert!(mostrado.contains(m["content"].as_str().unwrap()));
        }
    }

    #[test]
    fn resposta_que_nao_e_roteiro_e_recusada() {
        for ruim in ["não sei", "{\"passos\":[]}", r#"{"formato":"fenkra-roteiro","format_version":1,"passos":[{"comando":"exportar"}]}"#] {
            assert_eq!(enviar(preparar(&ligada(), "x", None).unwrap().confirmar("sim").unwrap(), &servidor(ruim)).unwrap_err().codigo, "ia");
        }
    }

    #[test]
    fn chave_nao_aparece_em_lugar_nenhum() {
        let k = Chave::nova("segredo123").unwrap();
        assert_eq!(format!("{k:?}"), "Chave(…)");
        assert_eq!(k.esconder("token segredo123 inválido"), "token … inválido");
        assert!(Chave::nova("a\r\nX: b").is_err());
        // a chave colada no lugar do nome da variável é recusada, sem ser repetida
        let c = Configuracao { variavel_da_chave: Some("sk-abc123".into()), ..ligada() };
        let m = c.conferir().unwrap_err().mensagem;
        assert!(!m.contains("abc123"), "{m}");
    }

    #[test]
    fn so_a_propria_maquina() {
        for bom in ["http://127.0.0.1:8080/v1", "http://localhost:1234/api/chat", "http://[::1]:80/x", "http://localhost"] {
            Endereco::ler(bom).unwrap();
        }
        for ruim in ["https://exemplo.org/v1", "http://exemplo.org/v1", "http://127.0.0.1.exemplo.org/", "http://localhost@exemplo.org/", "http://10.0.0.2:80/", "http://127.0.0.1:80/a b", "127.0.0.1:80", ""] {
            assert!(Endereco::ler(ruim).is_err(), "{ruim}");
        }
    }

    #[test]
    fn resposta_http_com_erro_diz_o_codigo() {
        assert_eq!(resposta_http("HTTP/1.0 200 OK\r\nA: b\r\n\r\n{}").unwrap(), "{}");
        assert!(resposta_http("HTTP/1.0 401 Nao\r\n\r\nsem acesso").unwrap_err().mensagem.contains("401"));
        assert!(resposta_http("lixo").is_err());
    }

    #[test]
    fn configuracao_gravada_volta_igual() {
        let d = std::env::temp_dir().join(format!("fenkra-ia-{}", std::process::id()));
        let a = d.join("Fenkra").join("ia.json");
        let c = Configuracao { variavel_da_chave: Some("MINHA_CHAVE".into()), ..ligada() };
        c.gravar(&a).unwrap();
        assert_eq!(Configuracao::ler(&a).unwrap(), c);
        std::fs::write(&a, "{").unwrap();
        assert!(Configuracao::ler(&a).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
