// SPDX-License-Identifier: LGPL-2.1-or-later
//! Cliente do servidor. Sem arquivo de autoridade só conecta neste computador (direto ou pela
//! ponta local de um túnel); com ele, usa TLS e confere o certificado.

use crate::protocolo::{escrever, ler, Pedido, Resposta};
use crate::tls::{self, Fluxo};
use crate::SEM_CIFRA;
use fenkra_project::seguro::gravar_atomico;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::Duration;

const MAXIMO_RESPOSTA: usize = 64 * 1024 * 1024;

/// De onde veio um arquivo baixado; fica ao lado dele em `<arquivo>.base`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Base {
    pub projeto: String,
    pub id: u64,
    pub versao: String,
}

fn caminho_base(arquivo: &Path) -> PathBuf {
    let mut s = arquivo.as_os_str().to_os_string();
    s.push(".base");
    PathBuf::from(s)
}

pub fn ler_base(arquivo: &Path) -> Result<Option<Base>, String> {
    match std::fs::read(caminho_base(arquivo)) {
        Ok(b) => serde_json::from_slice(&b).map(Some).map_err(|e| format!("arquivo .base ilegível: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

pub fn anotar_base(arquivo: &Path, base: &Base) -> Result<(), String> {
    let j = serde_json::to_vec(base).map_err(|e| e.to_string())?;
    gravar_atomico(&caminho_base(arquivo), &j).map_err(|e| e.to_string())
}

pub struct Cliente {
    c: Box<dyn Fluxo>,
}

impl Cliente {
    /// Sem TLS: só neste computador.
    pub fn conectar(endereco: &str) -> Result<Cliente, String> {
        Cliente::conectar_com(endereco, None)
    }

    pub fn conectar_com(endereco: &str, autoridade: Option<&Path>) -> Result<Cliente, String> {
        let enderecos: Vec<_> = endereco.to_socket_addrs().map_err(|e| format!("endereço inválido ({e}); use nome:porta, como 127.0.0.1:7745"))?.collect();
        if autoridade.is_none() && enderecos.iter().any(|a| !a.ip().is_loopback()) {
            return Err(SEM_CIFRA.into());
        }
        let c = TcpStream::connect(enderecos.as_slice()).map_err(|e| format!("não consegui conectar em {endereco}: {e}. O servidor está ligado?"))?;
        let prazo = Some(Duration::from_secs(60));
        c.set_read_timeout(prazo).map_err(|e| e.to_string())?;
        c.set_write_timeout(prazo).map_err(|e| e.to_string())?;
        let c: Box<dyn Fluxo> = match autoridade {
            None => Box::new(c),
            Some(a) => {
                let nome = endereco.rsplit_once(':').map_or(endereco, |(h, _)| h).trim_matches(['[', ']']);
                Box::new(tls::conectar(c, nome, a)?)
            }
        };
        Ok(Cliente { c })
    }

    pub fn pedir(&mut self, pedido: &Pedido) -> Result<Value, String> {
        escrever(&mut self.c, pedido).map_err(|e| format!("a conexão caiu ao enviar: {e}"))?;
        let corpo = ler(&mut self.c, MAXIMO_RESPOSTA, Duration::from_secs(120)).map_err(|e| format!("o servidor não respondeu: {e}"))?;
        let r: Resposta = serde_json::from_slice(&corpo).map_err(|e| format!("resposta ilegível: {e}"))?;
        if r.ok {
            Ok(r.dados)
        } else {
            Err(r.erro)
        }
    }

    pub fn entrar(&mut self, usuario: &str, senha: &str) -> Result<(), String> {
        self.pedir(&Pedido::Entrar { usuario: usuario.into(), senha: senha.into() }).map(|_| ())
    }
}
