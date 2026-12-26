// SPDX-License-Identifier: LGPL-2.1-or-later
//! Mensagens: 4 bytes com o tamanho (big-endian) e um JSON. O tamanho é conferido antes de ler.

use serde::{Deserialize, Serialize};
use std::io::{Error, ErrorKind, Read, Write};
use std::time::{Duration, Instant};

/// Ponto de vista no 3D.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    pub alvo: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    pub ortho: bool,
}

/// Pedidos do cliente. Sem `Debug` de propósito: `Entrar` carrega a senha.
#[derive(Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Pedido {
    Entrar { usuario: String, senha: String },
    Projetos,
    CriarProjeto { projeto: String },
    Documentos { projeto: String },
    Historico { projeto: String, id: u64 },
    /// sem `id` é documento novo; com `id`, `base` é a versão de que se partiu
    Enviar { projeto: String, id: Option<u64>, base: Option<String>, conteudo: String, nota: String },
    Baixar { projeto: String, id: u64, versao: Option<String> },
    Reservar { projeto: String, id: u64 },
    Soltar { projeto: String, id: u64, forcar: bool },
    Liberar { projeto: String, id: u64, comentario: String },
    /// sem `id`, só lista quem está no projeto; com `id`, entra ou renova no documento
    Presenca { projeto: String, id: Option<u64>, estacao: String, ramo: String },
    SairPresenca { projeto: String, estacao: String },
    AoVivoCriar { projeto: String },
    AoVivoConvidar { sessao: String },
    AoVivoPedir { codigo: String },
    AoVivoResponder { sessao: String, usuario: String, aceitar: bool },
    AoVivoPublicar { sessao: String, camera: Camera, versao: u64, documento: Option<String> },
    /// `tenho` é a versão do documento que o convidado já recebeu
    AoVivoVer { sessao: String, tenho: u64 },
    AoVivoSair { sessao: String },
    AoVivoFalar { sessao: String, texto: String },
    AoVivoPedirControle { sessao: String },
    /// `usuario` ausente: o dono retoma
    AoVivoControle { sessao: String, usuario: Option<String> },
    /// câmera de quem está com o controle
    AoVivoMover { sessao: String, camera: Camera },
    /// o dono deixa (ou não) quem assiste salvar e exportar uma cópia; sem este pedido, não deixa
    AoVivoPermitirCopia { sessao: String, permitir: bool },
}

#[derive(Serialize, Deserialize)]
pub struct Resposta {
    pub ok: bool,
    #[serde(default)]
    pub dados: serde_json::Value,
    #[serde(default)]
    pub erro: String,
}

pub fn escrever<T: Serialize>(w: &mut impl Write, valor: &T) -> std::io::Result<()> {
    let corpo = serde_json::to_vec(valor)?;
    let n = u32::try_from(corpo.len()).map_err(|_| Error::new(ErrorKind::InvalidData, "mensagem grande demais"))?;
    w.write_all(&n.to_be_bytes())?;
    w.write_all(&corpo)?;
    w.flush()
}

/// Lê uma mensagem de até `maximo` bytes, inteira em no máximo `prazo` (contra quem envia a conta-gotas).
pub fn ler(r: &mut impl Read, maximo: usize, prazo: Duration) -> std::io::Result<Vec<u8>> {
    let mut cabecalho = [0u8; 4];
    r.read_exact(&mut cabecalho)?;
    let n = u32::from_be_bytes(cabecalho) as usize;
    if n > maximo {
        return Err(Error::new(ErrorKind::InvalidData, format!("mensagem de {n} bytes passa do limite de {maximo}")));
    }
    let inicio = Instant::now();
    let mut corpo = Vec::new();
    let mut parte = [0u8; 16 * 1024];
    while corpo.len() < n {
        if inicio.elapsed() > prazo {
            return Err(Error::new(ErrorKind::TimedOut, "envio demorado demais"));
        }
        let falta = (n - corpo.len()).min(parte.len());
        match r.read(&mut parte[..falta])? {
            0 => return Err(Error::new(ErrorKind::UnexpectedEof, "a conexão fechou no meio da mensagem")),
            lidos => corpo.extend_from_slice(&parte[..lidos]),
        }
    }
    Ok(corpo)
}
