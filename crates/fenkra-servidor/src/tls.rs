// SPDX-License-Identifier: LGPL-2.1-or-later
//! TLS (rustls com o provedor `ring`) e o fluxo de rede com prazo. O cliente sempre confere o
//! certificado contra o arquivo de autoridade informado; não existe opção para aceitar sem conferir.

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName};
use rustls::{ClientConfig, ClientConnection, RootCertStore, ServerConfig, ServerConnection, StreamOwned};
use std::io::{Error, ErrorKind, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Qualquer fluxo de bytes usado pelo cliente.
pub trait Fluxo: Read + Write + Send {}
impl<T: Read + Write + Send> Fluxo for T {}

/// Conexão com hora para acabar: quem envia a conta-gotas (inclusive no aperto de mão do TLS) é
/// cortado, porque o prazo é do conjunto e não de cada pedacinho.
pub struct Prazo {
    tcp: TcpStream,
    ate: Instant,
}

impl Prazo {
    pub fn new(tcp: TcpStream, duracao: Duration) -> Prazo {
        Prazo { tcp, ate: Instant::now() + duracao }
    }

    fn resta(&self) -> std::io::Result<Duration> {
        let r = self.ate.saturating_duration_since(Instant::now());
        if r.is_zero() {
            Err(Error::new(ErrorKind::TimedOut, "tempo de espera da conexão esgotado"))
        } else {
            Ok(r)
        }
    }
}

impl Read for Prazo {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        let r = self.resta()?;
        self.tcp.set_read_timeout(Some(r))?;
        self.tcp.read(b)
    }
}

impl Write for Prazo {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        let r = self.resta()?;
        self.tcp.set_write_timeout(Some(r))?;
        self.tcp.write(b)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.tcp.flush()
    }
}

/// Fluxo do lado do servidor, com TLS ou não.
pub trait Canal: Read + Write {
    /// dá mais `duracao` a partir de agora
    fn renovar(&mut self, duracao: Duration);
}

impl Canal for Prazo {
    fn renovar(&mut self, duracao: Duration) {
        self.ate = Instant::now() + duracao;
    }
}

impl Canal for StreamOwned<ServerConnection, Prazo> {
    fn renovar(&mut self, duracao: Duration) {
        self.sock.renovar(duracao);
    }
}

fn provedor() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn certificados(arquivo: &Path) -> Result<Vec<CertificateDer<'static>>, String> {
    let erro = |e: String| format!("não consegui ler o certificado {}: {e}. Use um arquivo PEM", arquivo.display());
    let lista = CertificateDer::pem_file_iter(arquivo)
        .map_err(|e| erro(e.to_string()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| erro(e.to_string()))?;
    if lista.is_empty() {
        return Err(erro("não há certificado no arquivo".into()));
    }
    Ok(lista)
}

pub(crate) fn servidor(certificado: &Path, chave: &Path) -> Result<Arc<ServerConfig>, String> {
    let cadeia = certificados(certificado)?;
    // o erro não repete o conteúdo do arquivo da chave
    let chave = PrivateKeyDer::from_pem_file(chave).map_err(|_| format!("não consegui ler a chave {}: use um arquivo PEM", chave.display()))?;
    let config = ServerConfig::builder_with_provider(provedor())
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_no_client_auth()
        .with_single_cert(cadeia, chave)
        .map_err(|e| format!("certificado e chave não combinam: {e}"))?;
    Ok(Arc::new(config))
}

/// Conecta o TLS e já faz o aperto de mão, para o erro de certificado aparecer com clareza.
pub(crate) fn conectar(mut tcp: TcpStream, nome: &str, autoridade: &Path) -> Result<StreamOwned<ClientConnection, TcpStream>, String> {
    let mut raizes = RootCertStore::empty();
    for c in certificados(autoridade)? {
        raizes.add(c).map_err(|e| format!("certificado de autoridade inválido: {e}"))?;
    }
    let config = ClientConfig::builder_with_provider(provedor())
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_root_certificates(raizes)
        .with_no_client_auth();
    let nome = ServerName::try_from(nome.to_string()).map_err(|_| format!("nome de servidor inválido: {nome}"))?;
    let mut conexao = ClientConnection::new(Arc::new(config), nome).map_err(|e| e.to_string())?;
    while conexao.is_handshaking() {
        conexao.complete_io(&mut tcp).map_err(|e| {
            format!("o certificado do servidor não foi aceito ou o servidor não usa TLS ({e}). Confira o arquivo de autoridade e o endereço")
        })?;
    }
    Ok(StreamOwned::new(conexao, tcp))
}
