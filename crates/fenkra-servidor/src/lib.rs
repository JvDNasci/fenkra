// SPDX-License-Identifier: LGPL-2.1-or-later
//! Servidor de projetos do Fenkra (B215, ADR 0126), hospedado por quem usa.
//!
//! Os projetos no servidor são pastas comuns do `fenkra-project`: mudar de pasta de rede para
//! servidor é copiar a pasta, com o histórico junto.
//!
//! Segurança: o programa não traz cifra própria, por isso só escuta e só conecta em endereço deste
//! computador. Fora dele, o caminho é um túnel cifrado (por exemplo SSH).

pub mod cliente;
pub mod copia;
pub mod nomes;
pub mod protocolo;
pub mod senha;
pub mod servidor;
pub mod usuarios;

/// Porta padrão do servidor.
pub const PORTA: u16 = 7745;

/// Explicação única para quando o endereço não é deste computador.
pub const SEM_CIFRA: &str = "recusado: este programa não cifra a conversa, então só aceita o próprio computador (127.0.0.1). \
Para usar pela rede ou pela internet, deixe o servidor em 127.0.0.1 e abra um túnel cifrado em cada computador: \
ssh -L 7745:127.0.0.1:7745 usuario@servidor. Depois conecte em 127.0.0.1:7745.";
