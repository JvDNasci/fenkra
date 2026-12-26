// SPDX-License-Identifier: LGPL-2.1-or-later
//! Usuários, limite de tentativas e trilha de auditoria.

use crate::nomes::nome_valido;
use crate::senha::{self, Custo};
use fenkra_project::seguro::gravar_atomico;
use fenkra_project::trava::Trava;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const ARQUIVO_USUARIOS: &str = "usuarios.json";
pub const ARQUIVO_AUDITORIA: &str = "auditoria.jsonl";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Papel {
    /// lista e baixa
    Leitor,
    /// também envia, reserva e cria projeto
    Projetista,
    /// também libera revisão e solta reserva de outra pessoa
    Admin,
}

impl Papel {
    pub fn de_texto(s: &str) -> Option<Papel> {
        match s.to_lowercase().as_str() {
            "leitor" => Some(Papel::Leitor),
            "projetista" => Some(Papel::Projetista),
            "admin" => Some(Papel::Admin),
            _ => None,
        }
    }
}

/// Sem `Debug` de propósito: o hash da senha não vai parar em registro por descuido.
#[derive(Clone, Serialize, Deserialize)]
pub struct Usuario {
    pub nome: String,
    pub senha: String,
    pub papel: Papel,
    /// projetos que pode ver; ausente = todos
    #[serde(default)]
    pub projetos: Option<Vec<String>>,
}

impl Usuario {
    pub fn pode_ver(&self, projeto: &str) -> bool {
        self.projetos.as_ref().is_none_or(|l| l.iter().any(|p| p.to_lowercase() == projeto.to_lowercase()))
    }
}

pub fn ler(dados: &Path) -> Result<Vec<Usuario>, String> {
    match std::fs::read(dados.join(ARQUIVO_USUARIOS)) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("{ARQUIVO_USUARIOS} inválido: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("não consegui ler {ARQUIVO_USUARIOS}: {e}")),
    }
}

/// Cria o usuário ou troca a senha, o papel e os projetos de um que já existe.
pub fn definir(dados: &Path, nome: &str, senha_nova: &str, papel: Papel, projetos: Option<Vec<String>>, custo: Custo) -> Result<(), String> {
    nome_valido(nome)?;
    let hash = senha::gerar(senha_nova, custo)?;
    std::fs::create_dir_all(dados).map_err(|e| e.to_string())?;
    let _t = Trava::obter(dados).map_err(|e| e.to_string())?;
    let mut todos = ler(dados)?;
    todos.retain(|u| u.nome.to_lowercase() != nome.to_lowercase());
    todos.push(Usuario { nome: nome.into(), senha: hash, papel, projetos });
    let json = serde_json::to_vec_pretty(&todos).map_err(|e| e.to_string())?;
    gravar_atomico(&dados.join(ARQUIVO_USUARIOS), &json).map_err(|e| e.to_string())?;
    // a cópia de segurança guardaria o hash da senha antiga
    let _ = std::fs::remove_file(fenkra_project::seguro::caminho_bak(&dados.join(ARQUIVO_USUARIOS)));
    Ok(())
}

/// Bloqueia uma conta depois de várias senhas erradas. Só recebe nomes que existem (mais um nome
/// único para todos os outros), então não cresce sem limite.
pub struct Limite {
    max: u32,
    bloqueio: Duration,
    falhas: HashMap<String, (u32, Instant)>,
}

impl Limite {
    pub fn new(max: u32, bloqueio: Duration) -> Self {
        Limite { max, bloqueio, falhas: HashMap::new() }
    }

    pub fn permitido(&mut self, chave: &str) -> bool {
        match self.falhas.get(chave) {
            Some((n, quando)) if quando.elapsed() < self.bloqueio => *n < self.max,
            Some(_) => {
                self.falhas.remove(chave);
                true
            }
            None => true,
        }
    }

    pub fn falhou(&mut self, chave: &str) {
        if self.falhas.len() > 4096 {
            let bloqueio = self.bloqueio;
            self.falhas.retain(|_, (_, quando)| quando.elapsed() < bloqueio);
        }
        let e = self.falhas.entry(chave.to_string()).or_insert((0, Instant::now()));
        *e = (e.0 + 1, Instant::now());
    }

    pub fn acertou(&mut self, chave: &str) {
        self.falhas.remove(chave);
    }
}

/// Uma linha por operação, só acréscimo. Nunca recebe senha nem conteúdo de arquivo.
pub fn auditar(dados: &Path, usuario: &str, operacao: &str, alvo: &str, ok: bool) -> std::io::Result<()> {
    let tempo = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut linha = serde_json::json!({ "tempo": tempo, "usuario": usuario, "operacao": operacao, "alvo": alvo, "ok": ok }).to_string();
    linha.push('\n');
    std::fs::OpenOptions::new().create(true).append(true).open(dados.join(ARQUIVO_AUDITORIA))?.write_all(linha.as_bytes())
}
