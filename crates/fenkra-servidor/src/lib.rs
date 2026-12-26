// SPDX-License-Identifier: LGPL-2.1-or-later
//! Servidor de projetos do Fenkra (B215, ADR 0126), hospedado por quem usa.
//!
//! Os projetos no servidor são pastas comuns do `fenkra-project`: mudar de pasta de rede para
//! servidor é copiar a pasta, com o histórico junto.
//!
//! Segurança: sem certificado, o servidor só escuta e o cliente só conecta neste computador. Para a
//! rede é preciso TLS (ou um túnel cifrado).

pub mod ao_vivo;
pub mod cliente;
pub mod copia;
pub mod nomes;
pub mod protocolo;
pub mod senha;
pub mod servidor;
pub mod tls;
pub mod usuarios;

/// Porta padrão do servidor.
pub const PORTA: u16 = 7745;

/// Explicação única para quando o endereço não é deste computador e não há TLS.
pub const SEM_CIFRA: &str = "recusado: sem TLS a conversa não é cifrada, então só vale o próprio computador (127.0.0.1). \
Para usar pela rede, ligue o servidor com --certificado e --chave e informe o arquivo de autoridade em cada computador; \
ou abra um túnel cifrado: ssh -L 7745:127.0.0.1:7745 usuario@servidor.";
