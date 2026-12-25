// SPDX-License-Identifier: LGPL-2.1-or-later
//! Cliente do servidor. Só conecta neste computador (direto ou pela ponta local de um túnel).

use crate::protocolo::{escrever, ler, Pedido, Resposta};
use crate::SEM_CIFRA;
use serde_json::Value;
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

const MAXIMO_RESPOSTA: usize = 64 * 1024 * 1024;

pub struct Cliente {
    c: TcpStream,
}

impl Cliente {
    pub fn conectar(endereco: &str) -> Result<Cliente, String> {
        let enderecos: Vec<_> = endereco.to_socket_addrs().map_err(|e| format!("endereço inválido ({e}); use 127.0.0.1:7745"))?.collect();
        if enderecos.iter().any(|a| !a.ip().is_loopback()) {
            return Err(SEM_CIFRA.into());
        }
        let c = TcpStream::connect(enderecos.as_slice()).map_err(|e| format!("não consegui conectar em {endereco}: {e}. O servidor está ligado?"))?;
        let prazo = Some(Duration::from_secs(120));
        c.set_read_timeout(prazo).map_err(|e| e.to_string())?;
        c.set_write_timeout(prazo).map_err(|e| e.to_string())?;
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
