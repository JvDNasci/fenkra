// SPDX-License-Identifier: LGPL-2.1-or-later
//! Conversor externo opcional (B212, ADR 0138). Formato fechado o Fenkra não decifra: quem tem um
//! conversor instalado descreve-o numa ficha, e o Fenkra o chama como processo separado e importa o
//! arquivo público que sair.
//!
//! A ficha é um JSON na pasta de conversores da pessoa. Ela roda um programa com os direitos de quem usa,
//! então só vale a dessa pasta: nunca uma que venha com o projeto ou com o arquivo. Os argumentos vão
//! direto ao programa, sem passar por um interpretador de comandos.

use crate::{ErroConv, Formato};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Variável que troca a pasta das fichas.
pub const VARIAVEL: &str = "FENKRA_CONVERSORES";
/// Maior ficha que se lê.
const MAIOR_FICHA: u64 = 64 * 1024;
/// Fichas demais numa pasta é pasta errada.
const LIMITE_FICHAS: usize = 100;
const PADRAO_S: u64 = 300;
/// Menor que o limite do `fenkra-conv`: quem encerra o programa externo é quem o abriu.
const MAIOR_ESPERA_S: u64 = 540;

/// O que a pessoa escreve sobre o conversor que instalou.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ficha {
    pub nome: String,
    /// caminho completo do programa, ou o nome dele quando está no PATH
    pub programa: String,
    /// argumentos, com `{entrada}` e `{saida}` no lugar dos arquivos
    pub argumentos: Vec<String>,
    /// extensões que ele lê, sem ponto
    pub le: Vec<String>,
    /// extensão do que ele grava; tem de ser um formato que o Fenkra lê, como `step`
    pub saida: String,
    /// de onde veio o programa: aparece no relatório de quem recebe a peça
    pub origem: String,
    /// o que ele perde na conversão
    pub limitacao: String,
    /// passa o arquivo original em vez de uma cópia: a montagem precisa dos arquivos vizinhos
    #[serde(default)]
    pub entrada_no_lugar: bool,
    #[serde(default)]
    pub limite_s: Option<u64>,
}

/// Situação de uma ficha, para a tela.
#[derive(Clone, Debug, PartialEq)]
pub enum Estado {
    /// programa achado neste caminho
    Pronto(PathBuf),
    SemPrograma,
    /// a ficha tem um erro, e a frase diz qual
    Invalida(&'static str),
}

impl Estado {
    /// Frase da tela; a interface traduz.
    pub fn frase(&self) -> &'static str {
        match self {
            Estado::Pronto(_) => PRONTO,
            Estado::SemPrograma => SEM_PROGRAMA,
            Estado::Invalida(m) => m,
        }
    }
}

const PRONTO: &str = "Pronto para usar.";
const SEM_PROGRAMA: &str = "Programa não encontrado: confira o campo programa da ficha.";
const ILEGIVEL: &str = "Ficha ilegível: confira os nomes dos campos e as vírgulas do JSON.";
const INCOMPLETA: &str = "Preencha nome, programa, origem e limitacao.";
const SEM_ARQUIVOS: &str = "Os argumentos precisam de {entrada} e {saida}.";
const EXTENSAO_RUIM: &str = "Em le, use extensões sem ponto, só com letras e números.";
const JA_LIDO: &str = "O Fenkra já lê uma das extensões da ficha: tire essa extensão de le.";
const SAIDA_RUIM: &str = "Em saida, use um formato que o Fenkra lê, como step.";
/// Frases que a tela mostra, para o teste de tradução.
pub const FRASES: &[&str] = &[PRONTO, SEM_PROGRAMA, ILEGIVEL, INCOMPLETA, SEM_ARQUIVOS, EXTENSAO_RUIM, JA_LIDO, SAIDA_RUIM];

#[derive(Clone, Debug, PartialEq)]
pub struct Conversor {
    /// nome do arquivo da ficha
    pub arquivo: String,
    /// ausente quando a ficha não se lê
    pub ficha: Option<Ficha>,
    pub estado: Estado,
}

/// Pasta das fichas, exista ou não.
pub fn pasta() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os(VARIAVEL).filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    std::env::var_os("APPDATA").or_else(|| std::env::var_os("HOME")).map(|a| PathBuf::from(a).join("Fenkra").join("conversores"))
}

fn achar_programa(nome: &str) -> Option<PathBuf> {
    let direto = Path::new(nome);
    if direto.is_absolute() {
        return direto.is_file().then(|| direto.to_path_buf());
    }
    // caminho relativo dependeria da pasta em que o Fenkra abriu
    if direto.components().count() != 1 {
        return None;
    }
    let pastas = std::env::var_os("PATH")?;
    std::env::split_paths(&pastas).filter(|p| p.is_absolute()).flat_map(|p| [".exe", ".cmd", ".bat", ""].map(|e| p.join(format!("{nome}{e}")))).find(|c| c.is_file())
}

fn conferir(f: &Ficha) -> Result<PathBuf, Estado> {
    if [&f.nome, &f.programa, &f.origem, &f.limitacao].iter().any(|t| t.trim().is_empty()) {
        return Err(Estado::Invalida(INCOMPLETA));
    }
    if !["{entrada}", "{saida}"].iter().all(|m| f.argumentos.iter().any(|a| a.contains(m))) {
        return Err(Estado::Invalida(SEM_ARQUIVOS));
    }
    if f.le.is_empty() || f.le.iter().any(|e| e.is_empty() || e.len() > 12 || !e.chars().all(|c| c.is_ascii_alphanumeric())) {
        return Err(Estado::Invalida(EXTENSAO_RUIM));
    }
    let conhecido = |e: &str| Formato::por_extensao(Path::new(&format!("x.{e}")));
    if f.le.iter().any(|e| conhecido(e).is_some()) {
        return Err(Estado::Invalida(JA_LIDO));
    }
    if conhecido(&f.saida).is_none() {
        return Err(Estado::Invalida(SAIDA_RUIM));
    }
    achar_programa(&f.programa).ok_or(Estado::SemPrograma)
}

fn ler_ficha(caminho: &Path) -> Conversor {
    let arquivo = caminho.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let pequena = std::fs::metadata(caminho).is_ok_and(|m| m.len() <= MAIOR_FICHA);
    let texto = if pequena { std::fs::read_to_string(caminho).ok() } else { None };
    let Some(ficha) = texto.and_then(|t| serde_json::from_str::<Ficha>(t.trim_start_matches('\u{feff}')).ok()) else {
        return Conversor { arquivo, ficha: None, estado: Estado::Invalida(ILEGIVEL) };
    };
    let estado = conferir(&ficha).map_or_else(|e| e, Estado::Pronto);
    Conversor { arquivo, ficha: Some(ficha), estado }
}

/// Todas as fichas de uma pasta, em ordem de nome. Pasta que não existe é o normal: ninguém é obrigado.
pub fn conversores_em(pasta: &Path) -> Vec<Conversor> {
    let Ok(itens) = std::fs::read_dir(pasta) else { return vec![] };
    let mut v: Vec<PathBuf> = itens.flatten().map(|i| i.path()).filter(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"))).take(LIMITE_FICHAS).collect();
    v.sort();
    v.iter().map(|p| ler_ficha(p)).collect()
}

/// As fichas da pessoa.
pub fn conversores() -> Vec<Conversor> {
    pasta().map(|p| conversores_em(&p)).unwrap_or_default()
}

/// Extensões que algum conversor pronto lê, para o seletor de arquivo.
pub fn extensoes() -> Vec<String> {
    let mut v: Vec<String> = conversores().into_iter().filter(|c| matches!(c.estado, Estado::Pronto(_))).filter_map(|c| c.ficha).flat_map(|f| f.le).map(|e| e.to_lowercase()).collect();
    v.sort();
    v.dedup();
    v
}

/// O conversor para um arquivo. `Ok(None)` se nenhuma ficha fala da extensão dele.
fn para(caminho: &Path) -> Result<Option<(Ficha, PathBuf)>, ErroConv> {
    let e = caminho.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut problema = None;
    for c in conversores() {
        let Some(f) = c.ficha else { continue };
        if !f.le.iter().any(|x| x.eq_ignore_ascii_case(&e)) {
            continue;
        }
        match c.estado {
            Estado::Pronto(p) => return Ok(Some((f, p))),
            outro => problema = Some(format!("o conversor externo '{}' (ficha {}) não pode ser usado. {}", f.nome, c.arquivo, outro.frase())),
        }
    }
    problema.map_or(Ok(None), |m| Err(ErroConv::Leitura(m)))
}

/// Pasta de trabalho, apagada no fim.
struct Temporaria(PathBuf);

impl Drop for Temporaria {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Temporaria {
    fn nova() -> Result<Temporaria, ErroConv> {
        static N: AtomicU64 = AtomicU64::new(0);
        let p = std::env::temp_dir().join(format!("fenkra_externo_{}_{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).map_err(|e| ErroConv::Leitura(format!("pasta temporária do conversor externo: {e}")))?;
        Ok(Temporaria(p))
    }
}

/// Arquivo público que o conversor externo gerou. A pasta dele some quando este valor sai de cena.
pub(crate) struct Convertido {
    pub ficha: Ficha,
    pub caminho: PathBuf,
    _pasta: Temporaria,
}

fn rodar(f: &Ficha, programa: &Path, pasta: &Path, entrada: &Path, saida: &Path) -> Result<(), ErroConv> {
    let troca = |a: &String| a.replace("{entrada}", &entrada.to_string_lossy()).replace("{saida}", &saida.to_string_lossy());
    // a saída de erro vai para um arquivo: um cano cheio pararia o programa
    let registro = pasta.join("erros.txt");
    let erros = std::fs::File::create(&registro).map(Stdio::from).unwrap_or_else(|_| Stdio::null());
    let mut c = Command::new(programa);
    c.current_dir(pasta).args(f.argumentos.iter().map(troca)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(erros);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: sem piscar um console
        c.creation_flags(0x0800_0000);
    }
    let mut filho = c.spawn().map_err(|e| ErroConv::Leitura(format!("o conversor externo '{}' não abriu ({}): {e}", f.nome, programa.display())))?;
    let limite = Duration::from_secs(f.limite_s.unwrap_or(PADRAO_S).clamp(1, MAIOR_ESPERA_S));
    let inicio = Instant::now();
    let estado = loop {
        if let Some(s) = filho.try_wait().map_err(|e| ErroConv::Leitura(e.to_string()))? {
            break s;
        }
        if inicio.elapsed() > limite {
            let _ = filho.kill();
            let _ = filho.wait();
            return Err(ErroConv::Leitura(format!("o conversor externo '{}' passou de {} s e foi encerrado: aumente limite_s na ficha se o arquivo for grande", f.nome, limite.as_secs())));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    // quem manda é o arquivo de saída: há conversor que devolve código diferente de zero em simples aviso
    if !std::fs::metadata(saida).is_ok_and(|m| m.is_file() && m.len() > 0) {
        let texto = std::fs::read(&registro).unwrap_or_default();
        let texto = String::from_utf8_lossy(&texto[texto.len().saturating_sub(4096)..]).to_string();
        let detalhe = texto.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or("sem mensagem");
        return Err(ErroConv::Leitura(format!("o conversor externo '{}' não gerou o arquivo (código {}): {detalhe}", f.nome, estado.code().unwrap_or(-1))));
    }
    Ok(())
}

/// Converte pelo programa da pessoa. `Ok(None)` se nenhuma ficha lê a extensão.
pub(crate) fn converter(origem: &Path) -> Result<Option<Convertido>, ErroConv> {
    let Some((ficha, programa)) = para(origem)? else { return Ok(None) };
    let pasta = Temporaria::nova()?;
    let ext = origem.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    // nome curto e sem acento: o programa de linha de comando pode não entender o caminho da pessoa
    let entrada = if ficha.entrada_no_lugar {
        std::path::absolute(origem).map_err(|e| ErroConv::Leitura(e.to_string()))?
    } else {
        let copia = pasta.0.join(format!("entrada.{ext}"));
        std::fs::copy(origem, &copia).map_err(|e| ErroConv::Leitura(format!("não foi possível ler '{}': {e}", origem.display())))?;
        copia
    };
    let saida = pasta.0.join(format!("saida.{}", ficha.saida.to_lowercase()));
    rodar(&ficha, &programa, &pasta.0, &entrada, &saida)?;
    // o nome do arquivo vira o nome da peça
    let tronco = origem.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Importado".into());
    let final_ = pasta.0.join(format!("{tronco}.{}", ficha.saida.to_lowercase()));
    let caminho = if !final_.exists() && std::fs::rename(&saida, &final_).is_ok() { final_ } else { saida };
    Ok(Some(Convertido { ficha, caminho, _pasta: pasta }))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn ficha() -> Ficha {
        Ficha { nome: "Conversor".into(), programa: "nao-existe-fenkra-teste".into(), argumentos: vec!["{entrada}".into(), "-o".into(), "{saida}".into()], le: vec!["xyz1".into()], saida: "step".into(), origem: "teste".into(), limitacao: "só geometria".into(), entrada_no_lugar: false, limite_s: None }
    }

    #[test]
    fn cada_erro_de_ficha_tem_a_sua_frase() {
        assert_eq!(conferir(&ficha()), Err(Estado::SemPrograma));
        for (f, m) in [
            (Ficha { origem: " ".into(), ..ficha() }, INCOMPLETA),
            (Ficha { argumentos: vec!["{entrada}".into()], ..ficha() }, SEM_ARQUIVOS),
            (Ficha { le: vec![".xyz1".into()], ..ficha() }, EXTENSAO_RUIM),
            (Ficha { le: vec!["step".into()], ..ficha() }, JA_LIDO),
            (Ficha { saida: "xyz1".into(), ..ficha() }, SAIDA_RUIM),
        ] {
            assert_eq!(conferir(&f), Err(Estado::Invalida(m)));
        }
        // caminho relativo não vale: dependeria de onde o programa abriu
        assert_eq!(conferir(&Ficha { programa: "pasta/conversor".into(), ..ficha() }), Err(Estado::SemPrograma));
    }

    #[test]
    fn pasta_ausente_e_lista_vazia() {
        assert!(conversores_em(Path::new("Z:/nao existe/conversores")).is_empty());
    }
}
