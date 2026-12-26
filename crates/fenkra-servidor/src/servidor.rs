// SPDX-License-Identifier: LGPL-2.1-or-later
//! O servidor: aceita conexões deste computador, confere a senha e opera as pastas de projeto.

use crate::ao_vivo::AoVivo;
use crate::nomes::{nome_valido, relativo_seguro, versao_valida};
use crate::protocolo::{escrever, ler, Pedido, Resposta};
use crate::senha::{self, Custo};
use crate::tls::{self, Canal, Prazo};
use crate::usuarios::{self, Limite, Papel, Usuario};
use crate::{PORTA, SEM_CIFRA};
use fenkra_core::Document;
use fenkra_project::colaboracao::Publicacao;
use fenkra_project::trava::Trava;
use fenkra_project::{Project, INDEX};
use serde_json::{json, Value};
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const PASTA_PROJETOS: &str = "projetos";

#[derive(Clone)]
pub struct Config {
    /// pasta com `usuarios.json`, `auditoria.jsonl` e `projetos/`
    pub dados: PathBuf,
    pub endereco: SocketAddr,
    /// tamanho máximo de mensagem antes e depois de entrar
    pub maximo_anonimo: usize,
    pub maximo: usize,
    pub conexoes: usize,
    pub tentativas: u32,
    pub bloqueio: Duration,
    /// custo do hash de comparação para usuário que não existe
    pub custo: Custo,
    /// certificado e chave em PEM; sem eles só vale o próprio computador
    pub tls: Option<(PathBuf, PathBuf)>,
    /// tempo para entrar com a senha, contado desde a conexão
    pub tempo_anonimo: Duration,
    /// tempo parado depois de entrar
    pub tempo: Duration,
    /// conexões simultâneas e senhas erradas por endereço de rede
    pub por_endereco: usize,
    pub tentativas_endereco: u32,
}

impl Config {
    pub fn new(dados: impl Into<PathBuf>) -> Self {
        Config {
            dados: dados.into(),
            endereco: SocketAddr::from((Ipv4Addr::LOCALHOST, PORTA)),
            maximo_anonimo: 4096,
            maximo: 32 * 1024 * 1024,
            conexoes: 16,
            tentativas: 5,
            bloqueio: Duration::from_secs(300),
            custo: Custo::default(),
            tls: None,
            tempo_anonimo: Duration::from_secs(30),
            tempo: Duration::from_secs(120),
            por_endereco: 4,
            tentativas_endereco: 20,
        }
    }
}

struct Estado {
    config: Config,
    limite: Mutex<Limite>,
    limite_endereco: Mutex<Limite>,
    enderecos: Mutex<HashMap<IpAddr, usize>>,
    tls: Option<Arc<ServerConfig>>,
    /// uma conferência de senha por vez: limita memória e processador gastos por quem tenta adivinhar
    conferencia: Mutex<String>,
    abertas: AtomicUsize,
    ao_vivo: Mutex<AoVivo>,
    codigos: Mutex<Limite>,
}

pub struct Servidor {
    listener: TcpListener,
    estado: Arc<Estado>,
}

impl Servidor {
    pub fn abrir(config: Config) -> Result<Servidor, String> {
        if !config.endereco.ip().is_loopback() && config.tls.is_none() {
            return Err(SEM_CIFRA.into());
        }
        let tls = config.tls.as_ref().map(|(c, k)| tls::servidor(c, k)).transpose()?;
        std::fs::create_dir_all(config.dados.join(PASTA_PROJETOS)).map_err(|e| format!("não consegui usar a pasta de dados: {e}"))?;
        if usuarios::ler(&config.dados)?.is_empty() {
            return Err("nenhum usuário cadastrado: crie o primeiro com `fenkra-servidor usuario <dados> <nome> admin`".into());
        }
        let listener = TcpListener::bind(config.endereco).map_err(|e| format!("não consegui escutar em {}: {e}", config.endereco))?;
        let falso = senha::gerar("senha que ninguem usa", config.custo)?;
        let limite = Limite::new(config.tentativas, config.bloqueio);
        let limite_endereco = Limite::new(config.tentativas_endereco, config.bloqueio);
        let codigos = Limite::new(config.tentativas, config.bloqueio);
        let estado = Estado {
            config,
            limite: Mutex::new(limite),
            limite_endereco: Mutex::new(limite_endereco),
            enderecos: Mutex::default(),
            tls,
            conferencia: Mutex::new(falso),
            abertas: AtomicUsize::new(0),
            ao_vivo: Mutex::default(),
            codigos: Mutex::new(codigos),
        };
        Ok(Servidor { listener, estado: Arc::new(estado) })
    }

    pub fn endereco(&self) -> std::io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    /// Atende até o programa ser encerrado.
    pub fn servir(self) {
        for conexao in self.listener.incoming() {
            let Ok(c) = conexao else { continue };
            let Ok(origem) = c.peer_addr().map(|a| a.ip()) else { continue };
            let estado = self.estado.clone();
            if estado.abertas.fetch_add(1, Ordering::SeqCst) >= estado.config.conexoes || !estado.ocupar(origem) {
                estado.abertas.fetch_sub(1, Ordering::SeqCst);
                continue;
            }
            std::thread::spawn(move || {
                atender_conexao(&estado, c, origem);
                estado.liberar(origem);
                estado.abertas.fetch_sub(1, Ordering::SeqCst);
            });
        }
    }
}

impl Estado {
    /// Conta a conexão do endereço de rede; o próprio computador só tem o limite geral.
    fn ocupar(&self, ip: IpAddr) -> bool {
        if ip.is_loopback() {
            return true;
        }
        let mut m = self.enderecos.lock().unwrap_or_else(|e| e.into_inner());
        let n = m.entry(ip).or_insert(0);
        if *n >= self.config.por_endereco {
            return false;
        }
        *n += 1;
        true
    }

    fn liberar(&self, ip: IpAddr) {
        let mut m = self.enderecos.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = m.get_mut(&ip) {
            *n -= 1;
            if *n == 0 {
                m.remove(&ip);
            }
        }
    }
}

fn erro(mensagem: impl Into<String>) -> Resposta {
    Resposta { ok: false, dados: Value::Null, erro: mensagem.into() }
}

fn atender_conexao(estado: &Estado, c: TcpStream, origem: IpAddr) {
    let canal = Prazo::new(c, estado.config.tempo_anonimo);
    match &estado.tls {
        None => atender(estado, canal, origem),
        Some(config) => {
            if let Ok(conexao) = ServerConnection::new(config.clone()) {
                atender(estado, StreamOwned::new(conexao, canal), origem);
            }
        }
    }
}

fn atender(estado: &Estado, mut c: impl Canal, origem: IpAddr) {
    let prazo = estado.config.tempo;
    let mut quem: Option<Usuario> = None;
    let mut erradas = 0;
    loop {
        let maximo = if quem.is_some() { estado.config.maximo } else { estado.config.maximo_anonimo };
        // sem entrar, o prazo corre desde a conexão; depois de entrar, renova a cada pedido
        let corpo = match ler(&mut c, maximo, prazo) {
            Ok(b) => b,
            Err(e) => {
                if e.kind() == std::io::ErrorKind::InvalidData {
                    let _ = escrever(&mut c, &erro(e.to_string()));
                }
                return;
            }
        };
        // o erro do serde não é repassado: ele pode citar trechos do pedido
        let Ok(pedido) = serde_json::from_slice::<Pedido>(&corpo) else {
            let _ = escrever(&mut c, &erro("pedido inválido"));
            return;
        };
        let resposta = match pedido {
            Pedido::Entrar { usuario, senha } => match entrar(estado, &usuario, &senha, origem) {
                Ok(u) => {
                    let dados = json!({ "usuario": u.nome });
                    quem = Some(u);
                    Resposta { ok: true, dados, erro: String::new() }
                }
                Err(e) => {
                    quem = None;
                    erradas += 1;
                    erro(e)
                }
            },
            p => match &quem {
                None => erro("entre com usuário e senha primeiro"),
                Some(u) => atender_pedido(estado, u, p),
            },
        };
        if quem.is_some() {
            c.renovar(prazo);
        }
        if escrever(&mut c, &resposta).is_err() || erradas >= 3 {
            return;
        }
    }
}

fn atender_pedido(estado: &Estado, u: &Usuario, p: Pedido) -> Resposta {
    let dados = &estado.config.dados;
    let (operacao, alvo) = descrever(&p);
    // o acompanhamento da sessão ao vivo repete várias vezes por segundo: não enche a auditoria
    let repetido = matches!(p, Pedido::AoVivoVer { .. } | Pedido::AoVivoPublicar { .. } | Pedido::AoVivoMover { .. });
    let r = match p {
        p @ (Pedido::AoVivoCriar { .. }
        | Pedido::AoVivoConvidar { .. }
        | Pedido::AoVivoPedir { .. }
        | Pedido::AoVivoResponder { .. }
        | Pedido::AoVivoPublicar { .. }
        | Pedido::AoVivoVer { .. }
        | Pedido::AoVivoSair { .. }
        | Pedido::AoVivoFalar { .. }
        | Pedido::AoVivoPedirControle { .. }
        | Pedido::AoVivoControle { .. }
        | Pedido::AoVivoMover { .. }
        | Pedido::AoVivoPermitirCopia { .. }) => sessao_ao_vivo(estado, u, p),
        p => executar(dados, u, p),
    };
    if !repetido || r.is_err() {
        if let Err(e) = usuarios::auditar(dados, &u.nome, operacao, &alvo, r.is_ok()) {
            eprintln!("aviso: não consegui gravar a auditoria: {e}");
        }
    }
    match r {
        Ok(dados) => Resposta { ok: true, dados, erro: String::new() },
        Err(e) => erro(e),
    }
}

fn sessao_ao_vivo(estado: &Estado, u: &Usuario, pedido: Pedido) -> Result<Value, String> {
    let agora = Instant::now();
    let mut v = estado.ao_vivo.lock().unwrap_or_else(|e| e.into_inner());
    match pedido {
        Pedido::AoVivoCriar { projeto } => {
            pode_escrever(u)?;
            abrir(&estado.config.dados, u, &projeto)?;
            let (sessao, codigo) = v.criar(&u.nome, &projeto, agora)?;
            Ok(json!({ "sessao": sessao, "codigo": codigo }))
        }
        Pedido::AoVivoConvidar { sessao } => Ok(json!({ "codigo": v.convidar(&sessao, &u.nome, agora)? })),
        Pedido::AoVivoPedir { codigo } => {
            let mut limite = estado.codigos.lock().unwrap_or_else(|e| e.into_inner());
            if !limite.permitido(&u.nome) {
                return Err("muitos códigos errados; espere alguns minutos".into());
            }
            match v.pedir(&codigo, &u.nome, |p| u.pode_ver(p), agora) {
                Ok((sessao, anfitriao)) => {
                    limite.acertou(&u.nome);
                    Ok(json!({ "sessao": sessao, "anfitriao": anfitriao }))
                }
                Err(e) => {
                    limite.falhou(&u.nome);
                    Err(e)
                }
            }
        }
        Pedido::AoVivoResponder { sessao, usuario, aceitar } => {
            v.responder(&sessao, &u.nome, &usuario, aceitar, agora)?;
            Ok(Value::Null)
        }
        Pedido::AoVivoPublicar { sessao, camera, versao, documento } => {
            v.publicar(&sessao, &u.nome, camera, versao, documento, agora)?;
            Ok(Value::Null)
        }
        Pedido::AoVivoVer { sessao, tenho } => v.ver(&sessao, &u.nome, tenho, agora),
        Pedido::AoVivoSair { sessao } => {
            v.sair(&sessao, &u.nome, agora);
            Ok(Value::Null)
        }
        Pedido::AoVivoFalar { sessao, texto } => {
            v.falar(&sessao, &u.nome, &texto, agora)?;
            Ok(Value::Null)
        }
        Pedido::AoVivoPedirControle { sessao } => {
            v.pedir_controle(&sessao, &u.nome, agora)?;
            Ok(Value::Null)
        }
        Pedido::AoVivoControle { sessao, usuario } => {
            v.controle(&sessao, &u.nome, usuario, agora)?;
            Ok(Value::Null)
        }
        Pedido::AoVivoMover { sessao, camera } => {
            v.mover(&sessao, &u.nome, camera, agora)?;
            Ok(Value::Null)
        }
        Pedido::AoVivoPermitirCopia { sessao, permitir } => {
            v.permitir_copia(&sessao, &u.nome, permitir, agora)?;
            Ok(Value::Null)
        }
        _ => Err("pedido inválido".into()),
    }
}

fn entrar(estado: &Estado, nome: &str, senha_dada: &str, origem: IpAddr) -> Result<Usuario, String> {
    let endereco = origem.to_string();
    if !origem.is_loopback() && !estado.limite_endereco.lock().unwrap_or_else(|e| e.into_inner()).permitido(&endereco) {
        return Err("muitas tentativas erradas; espere alguns minutos".into());
    }
    let falso = estado.conferencia.lock().unwrap_or_else(|e| e.into_inner());
    let dados = &estado.config.dados;
    let usuario = usuarios::ler(dados)?.into_iter().find(|u| u.nome.to_lowercase() == nome.to_lowercase());
    // nomes que não existem dividem a mesma contagem e nunca aparecem na auditoria
    let chave = usuario.as_ref().map(|u| u.nome.clone()).unwrap_or_else(|| "?".into());
    let mut limite = estado.limite.lock().unwrap_or_else(|e| e.into_inner());
    if !limite.permitido(&chave) {
        return Err("muitas tentativas erradas; espere alguns minutos".into());
    }
    let confere = senha::conferir(senha_dada, usuario.as_ref().map_or(falso.as_str(), |u| u.senha.as_str()));
    let r = match usuario {
        Some(u) if confere => {
            limite.acertou(&chave);
            Ok(u)
        }
        _ => {
            limite.falhou(&chave);
            if !origem.is_loopback() {
                estado.limite_endereco.lock().unwrap_or_else(|e| e.into_inner()).falhou(&endereco);
            }
            Err("usuário ou senha incorretos".to_string())
        }
    };
    if let Err(e) = usuarios::auditar(dados, &chave, "entrar", "", r.is_ok()) {
        eprintln!("aviso: não consegui gravar a auditoria: {e}");
    }
    r
}

/// Nome da operação e alvo para a auditoria (sem conteúdo nem comentário).
fn descrever(p: &Pedido) -> (&'static str, String) {
    use Pedido::*;
    match p {
        Entrar { .. } => ("entrar", String::new()),
        Projetos => ("projetos", String::new()),
        CriarProjeto { projeto } => ("criar_projeto", projeto.clone()),
        Documentos { projeto } => ("documentos", projeto.clone()),
        Historico { projeto, id } => ("historico", format!("{projeto}/{id}")),
        Enviar { projeto, id, .. } => ("enviar", format!("{projeto}/{}", id.map_or("novo".into(), |i| i.to_string()))),
        Baixar { projeto, id, .. } => ("baixar", format!("{projeto}/{id}")),
        Reservar { projeto, id } => ("reservar", format!("{projeto}/{id}")),
        Soltar { projeto, id, .. } => ("soltar", format!("{projeto}/{id}")),
        Liberar { projeto, id, .. } => ("liberar", format!("{projeto}/{id}")),
        Presenca { projeto, .. } => ("presenca", projeto.clone()),
        SairPresenca { projeto, .. } => ("sair_presenca", projeto.clone()),
        AoVivoCriar { projeto } => ("ao_vivo_criar", projeto.clone()),
        AoVivoConvidar { .. } => ("ao_vivo_convidar", String::new()),
        // o código não vai para a auditoria
        AoVivoPedir { .. } => ("ao_vivo_pedir", String::new()),
        AoVivoResponder { usuario, aceitar, .. } => (if *aceitar { "ao_vivo_aceitar" } else { "ao_vivo_recusar" }, usuario.chars().take(64).collect()),
        AoVivoPublicar { .. } => ("ao_vivo_publicar", String::new()),
        AoVivoVer { .. } => ("ao_vivo_ver", String::new()),
        AoVivoSair { .. } => ("ao_vivo_sair", String::new()),
        // o texto da conversa não vai para a auditoria
        AoVivoFalar { .. } => ("ao_vivo_falar", String::new()),
        AoVivoPedirControle { .. } => ("ao_vivo_pedir_controle", String::new()),
        AoVivoControle { usuario, .. } => ("ao_vivo_controle", usuario.as_deref().unwrap_or("retomado").chars().take(64).collect()),
        AoVivoMover { .. } => ("ao_vivo_mover", String::new()),
        AoVivoPermitirCopia { permitir, .. } => ("ao_vivo_copia", if *permitir { "permitida" } else { "bloqueada" }.to_string()),
    }
}

fn pasta(dados: &Path, u: &Usuario, projeto: &str) -> Result<PathBuf, String> {
    nome_valido(projeto)?;
    if !u.pode_ver(projeto) {
        return Err("você não tem acesso a este projeto".into());
    }
    Ok(dados.join(PASTA_PROJETOS).join(projeto))
}

fn abrir(dados: &Path, u: &Usuario, projeto: &str) -> Result<Project, String> {
    let raiz = pasta(dados, u, projeto)?;
    if !raiz.join(INDEX).is_file() {
        return Err("projeto não encontrado".into());
    }
    let mut p = Project::open(&raiz).map_err(|e| e.to_string())?;
    if p.index.documents.iter().any(|d| !relativo_seguro(&d.file)) {
        return Err("o índice deste projeto aponta para fora da pasta; o servidor não vai abri-lo".into());
    }
    p.autor = u.nome.clone();
    p.papeis = match u.papel {
        Papel::Leitor => vec![],
        Papel::Projetista => vec!["projetista".into()],
        Papel::Admin => vec!["projetista".into(), "aprovador".into()],
    };
    Ok(p)
}

fn pode_escrever(u: &Usuario) -> Result<(), String> {
    match u.papel {
        Papel::Leitor => Err("seu acesso é só de leitura".into()),
        _ => Ok(()),
    }
}

fn executar(dados: &Path, u: &Usuario, pedido: Pedido) -> Result<Value, String> {
    let texto = |e: fenkra_project::ProjectError| e.to_string();
    match pedido {
        Pedido::Entrar { .. } => Err("a conexão já está autenticada".into()),
        Pedido::Projetos => {
            let mut nomes: Vec<String> = std::fs::read_dir(dados.join(PASTA_PROJETOS))
                .map_err(|e| e.to_string())?
                .flatten()
                .filter(|e| e.path().join(INDEX).is_file())
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|n| u.pode_ver(n))
                .collect();
            nomes.sort();
            Ok(json!(nomes))
        }
        Pedido::CriarProjeto { projeto } => {
            pode_escrever(u)?;
            let raiz = pasta(dados, u, &projeto)?;
            let _t = Trava::obter(dados).map_err(|e| e.to_string())?;
            if raiz.exists() {
                return Err("já existe um projeto com este nome".into());
            }
            Project::create(&raiz, &projeto).map_err(texto)?;
            Ok(json!({ "projeto": projeto }))
        }
        Pedido::Documentos { projeto } => {
            let p = abrir(dados, u, &projeto)?;
            let reservas = p.reservas().map_err(texto)?;
            let lista: Vec<Value> = p
                .index
                .documents
                .iter()
                .map(|d| {
                    json!({
                        "id": d.id, "pn": d.pn, "nome": d.name, "estado": d.state.label(),
                        "versao": d.versions.last().map(|v| v.hash.clone()),
                        "revisao": d.current_revision().map(|r| r.label.clone()),
                        "reservado_por": reservas.get(&d.id).map(|r| r.quem.clone()),
                    })
                })
                .collect();
            Ok(json!(lista))
        }
        Pedido::Historico { projeto, id } => {
            let p = abrir(dados, u, &projeto)?;
            let d = p.entry(id).map_err(texto)?;
            Ok(json!({ "versoes": d.versions, "revisoes": d.revisions }))
        }
        Pedido::Enviar { projeto, id, base, conteudo, nota } => {
            pode_escrever(u)?;
            let doc = Document::from_json(&conteudo).map_err(|_| "o arquivo enviado não é uma peça do Fenkra".to_string())?;
            let mut p = abrir(dados, u, &projeto)?;
            match id {
                Some(id) => {
                    let base = base.ok_or("diga de qual versão você partiu (baixe o documento antes de enviar)")?;
                    let r = p.publicar(id, &doc, &base, &nota).map_err(texto)?;
                    Ok(match r {
                        Publicacao::Gravada { id, hash } => json!({ "situacao": "gravada", "id": id, "versao": hash }),
                        Publicacao::SemMudanca { id, hash } => json!({ "situacao": "sem_mudanca", "id": id, "versao": hash }),
                        Publicacao::Conflito { autor, .. } => {
                            return Err(format!(
                                "conflito: {autor} enviou uma versão depois da que você baixou. Nada foi gravado e o seu arquivo continua com você; \
                                 baixe a versão atual com outro nome, refaça a sua mudança nela e envie de novo"
                            ))
                        }
                    })
                }
                None => {
                    let _t = Trava::obter(&p.root).map_err(|e| e.to_string())?;
                    p.recarregar().map_err(texto)?;
                    if let Some(d) = p.index.documents.iter().find(|d| !doc.uid.esta_vazio() && d.uid == doc.uid.0) {
                        return Err(format!("este documento já está no projeto com o número {}; baixe-o e envie como nova versão", d.id));
                    }
                    let id = p.add_document(doc).map_err(texto)?;
                    let versao = p.entry(id).map_err(texto)?.versions.last().map(|v| v.hash.clone());
                    Ok(json!({ "situacao": "gravada", "id": id, "versao": versao }))
                }
            }
        }
        Pedido::Baixar { projeto, id, versao } => {
            let p = abrir(dados, u, &projeto)?;
            let d = p.entry(id).map_err(texto)?;
            let hash = versao.or_else(|| d.versions.last().map(|v| v.hash.clone())).ok_or("o documento não tem versão")?;
            versao_valida(&hash)?;
            if !d.versions.iter().any(|v| v.hash == hash) {
                return Err("esta versão não é deste documento".into());
            }
            let conteudo = std::fs::read_to_string(p.root.join(".versoes").join(format!("{hash}.fkp"))).map_err(|e| format!("versão ilegível: {e}"))?;
            Ok(json!({ "conteudo": conteudo, "versao": hash, "nome": d.name }))
        }
        Pedido::Reservar { projeto, id } => {
            pode_escrever(u)?;
            abrir(dados, u, &projeto)?.reservar(id).map_err(texto)?;
            Ok(json!({ "reservado_por": u.nome }))
        }
        Pedido::Soltar { projeto, id, forcar } => {
            pode_escrever(u)?;
            if forcar && u.papel != Papel::Admin {
                return Err("só o administrador solta a reserva de outra pessoa".into());
            }
            abrir(dados, u, &projeto)?.soltar_reserva(id, forcar).map_err(texto)?;
            Ok(Value::Null)
        }
        Pedido::Liberar { projeto, id, comentario } => {
            pode_escrever(u)?;
            let letra = abrir(dados, u, &projeto)?.release(id, &comentario).map_err(texto)?;
            Ok(json!({ "revisao": letra }))
        }
        // quem só lê também aparece: saber que alguém está olhando é o objetivo
        Pedido::Presenca { projeto, id, estacao, ramo } => {
            let p = abrir(dados, u, &projeto)?;
            let lista = match id {
                Some(id) => p.marcar_presenca(id, &estacao, &ramo).map_err(texto)?,
                None => p.presentes(),
            };
            Ok(json!(lista))
        }
        Pedido::SairPresenca { projeto, estacao } => {
            abrir(dados, u, &projeto)?.sair_presenca(&estacao).map_err(texto)?;
            Ok(Value::Null)
        }
        Pedido::AoVivoCriar { .. }
        | Pedido::AoVivoConvidar { .. }
        | Pedido::AoVivoPedir { .. }
        | Pedido::AoVivoResponder { .. }
        | Pedido::AoVivoPublicar { .. }
        | Pedido::AoVivoVer { .. }
        | Pedido::AoVivoSair { .. }
        | Pedido::AoVivoFalar { .. }
        | Pedido::AoVivoPedirControle { .. }
        | Pedido::AoVivoControle { .. }
        | Pedido::AoVivoMover { .. }
        | Pedido::AoVivoPermitirCopia { .. } => Err("pedido inválido".into()),
    }
}
