// SPDX-License-Identifier: LGPL-2.1-or-later
//! B215: segurança do servidor e duas pessoas gravando ao mesmo tempo.

use fenkra_core::Document;
use fenkra_servidor::cliente::Cliente;
use fenkra_servidor::protocolo::{ler, Pedido};
use fenkra_servidor::senha::Custo;
use fenkra_servidor::servidor::{Config, Servidor};
use fenkra_servidor::usuarios::{self, Papel};
use serde_json::{json, Value};
use std::io::Write;
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

const SENHA: &str = "cavalo-bateria-grampo";
const CUSTO: Custo = Custo { memoria_kib: 64, voltas: 1 };

fn ligar(nome: &str) -> (PathBuf, SocketAddr) {
    let dados = std::env::temp_dir().join(format!("fenkra-servidor-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dados);
    for (u, papel, projetos) in [("ana", Papel::Admin, None), ("bia", Papel::Projetista, None), ("visita", Papel::Leitor, Some(vec!["Outro".to_string()]))] {
        usuarios::definir(&dados, u, SENHA, papel, projetos, CUSTO).unwrap();
    }
    let mut config = Config::new(&dados);
    config.endereco.set_port(0);
    config.custo = CUSTO;
    let s = Servidor::abrir(config).unwrap();
    let e = s.endereco().unwrap();
    std::thread::spawn(move || s.servir());
    (dados, e)
}

fn como(e: SocketAddr, usuario: &str) -> Cliente {
    let mut c = Cliente::conectar(&e.to_string()).unwrap();
    c.entrar(usuario, SENHA).unwrap();
    c
}

fn novo(c: &mut Cliente, nome: &str) -> Value {
    c.pedir(&Pedido::Enviar { projeto: "Kart".into(), id: None, base: None, conteudo: Document::new(nome).to_json(), nota: "n".into() }).unwrap()
}

#[test]
fn por_padrao_so_este_computador_e_rede_e_recusada_com_explicacao() {
    assert!(Config::new("x").endereco.ip().is_loopback());
    let mut config = Config::new(std::env::temp_dir().join("fenkra-servidor-rede"));
    config.endereco = "0.0.0.0:0".parse().unwrap();
    let erro = Servidor::abrir(config).err().unwrap();
    assert!(erro.contains("túnel"), "{erro}");
    let erro = Cliente::conectar("192.0.2.10:7745").err().unwrap();
    assert!(erro.contains("cifrada"), "{erro}");
}

#[test]
fn senha_nao_aparece_em_arquivo_nenhum_e_ha_limite_de_tentativas() {
    let (dados, e) = ligar("senha");
    como(e, "ana").pedir(&Pedido::Projetos).unwrap();
    for i in 0..5 {
        // cada conexão aceita no máximo 3 erros
        let mut c = Cliente::conectar(&e.to_string()).unwrap();
        assert!(c.entrar("bia", "palpite-errado-1").is_err(), "tentativa {i}");
    }
    let erro = Cliente::conectar(&e.to_string()).unwrap().entrar("bia", SENHA).unwrap_err();
    assert!(erro.contains("muitas tentativas"), "{erro}");
    como(e, "ana");
    for arquivo in ["usuarios.json", "auditoria.jsonl"] {
        let t = std::fs::read_to_string(dados.join(arquivo)).unwrap();
        assert!(!t.contains(SENHA) && !t.contains("palpite"), "{arquivo}");
    }
    let _ = std::fs::remove_dir_all(dados);
}

#[test]
fn sem_entrar_nada_funciona_e_mensagem_grande_e_recusada() {
    let (dados, e) = ligar("limite");
    let erro = Cliente::conectar(&e.to_string()).unwrap().pedir(&Pedido::Projetos).unwrap_err();
    assert!(erro.contains("entre com"), "{erro}");
    let mut c = TcpStream::connect(e).unwrap();
    c.write_all(&(10_000_000u32).to_be_bytes()).unwrap();
    let r = ler(&mut c, 4096, Duration::from_secs(10)).unwrap();
    assert!(String::from_utf8_lossy(&r).contains("limite"));
    let _ = std::fs::remove_dir_all(dados);
}

#[test]
fn caminhos_para_fora_da_pasta_sao_recusados_e_papeis_valem() {
    let (dados, e) = ligar("caminho");
    let mut ana = como(e, "ana");
    for nome in ["..", "../fora", "a/b", "a\\b", "C:\\x", "CON", ".oculto", ""] {
        assert!(ana.pedir(&Pedido::CriarProjeto { projeto: nome.into() }).is_err(), "{nome:?}");
    }
    ana.pedir(&Pedido::CriarProjeto { projeto: "Kart".into() }).unwrap();
    let id = novo(&mut ana, "Eixo")["id"].as_u64().unwrap();
    let ruim = Pedido::Baixar { projeto: "Kart".into(), id, versao: Some("../../usuarios".into()) };
    assert!(ana.pedir(&ruim).is_err());
    let mut visita = como(e, "visita");
    assert!(visita.pedir(&Pedido::Documentos { projeto: "Kart".into() }).is_err());
    assert!(visita.pedir(&Pedido::CriarProjeto { projeto: "Outro".into() }).is_err());
    assert_eq!(visita.pedir(&Pedido::Projetos).unwrap(), json!([]));
    let _ = std::fs::remove_dir_all(dados);
}

#[test]
fn dois_usuarios_gravando_ao_mesmo_tempo_nao_perdem_dado() {
    let (dados, e) = ligar("dois");
    como(e, "ana").pedir(&Pedido::CriarProjeto { projeto: "Kart".into() }).unwrap();
    let fios: Vec<_> = ["ana", "bia"]
        .into_iter()
        .map(|u| {
            std::thread::spawn(move || {
                let mut c = como(e, u);
                for i in 0..8 {
                    novo(&mut c, &format!("{u}-{i}"));
                }
            })
        })
        .collect();
    for f in fios {
        f.join().unwrap();
    }
    let mut ana = como(e, "ana");
    let lista = ana.pedir(&Pedido::Documentos { projeto: "Kart".into() }).unwrap();
    assert_eq!(lista.as_array().unwrap().len(), 16);

    // o mesmo documento: a segunda a enviar recebe conflito e a versão da primeira fica
    let b = ana.pedir(&Pedido::Baixar { projeto: "Kart".into(), id: 1, versao: None }).unwrap();
    let base = b["versao"].as_str().unwrap().to_string();
    let doc = Document::from_json(b["conteudo"].as_str().unwrap()).unwrap();
    let enviar = |c: &mut Cliente, descricao: &str| {
        let mut d = doc.clone();
        d.props.description = descricao.into();
        c.pedir(&Pedido::Enviar { projeto: "Kart".into(), id: Some(1), base: Some(base.clone()), conteudo: d.to_json(), nota: "n".into() })
    };
    enviar(&mut ana, "da ana").unwrap();
    let erro = enviar(&mut como(e, "bia"), "da bia").unwrap_err();
    assert!(erro.contains("conflito"), "{erro}");
    let atual = ana.pedir(&Pedido::Baixar { projeto: "Kart".into(), id: 1, versao: None }).unwrap();
    assert_eq!(Document::from_json(atual["conteudo"].as_str().unwrap()).unwrap().props.description, "da ana");
    let _ = std::fs::remove_dir_all(dados);
}

#[test]
fn presenca_mostra_o_outro_usuario_no_mesmo_documento() {
    let (dados, e) = ligar("presenca");
    let mut ana = como(e, "ana");
    ana.pedir(&Pedido::CriarProjeto { projeto: "Kart".into() }).unwrap();
    let id = novo(&mut ana, "Eixo")["id"].as_u64();
    let entrar = |c: &mut Cliente, estacao: &str| {
        c.pedir(&Pedido::Presenca { projeto: "Kart".into(), id, estacao: estacao.into(), ramo: "principal".into() }).unwrap()
    };
    assert_eq!(entrar(&mut ana, "pc1"), json!([]));
    let outros = entrar(&mut como(e, "bia"), "pc2");
    assert_eq!(outros[0]["quem"], "ana");
    let _ = std::fs::remove_dir_all(dados);
}

fn certificado(nome: &str) -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/certificados").join(nome)
}

fn ligar_com(nome: &str, ajustar: impl FnOnce(&mut Config)) -> (PathBuf, SocketAddr) {
    let dados = std::env::temp_dir().join(format!("fenkra-servidor-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dados);
    usuarios::definir(&dados, "ana", SENHA, Papel::Admin, None, CUSTO).unwrap();
    let mut config = Config::new(&dados);
    config.endereco.set_port(0);
    config.custo = CUSTO;
    ajustar(&mut config);
    let s = Servidor::abrir(config).unwrap();
    let e = s.endereco().unwrap();
    std::thread::spawn(move || s.servir());
    (dados, e)
}

#[test]
fn com_tls_o_cliente_confere_o_certificado() {
    let (dados, e) = ligar_com("tls", |c| c.tls = Some((certificado("servidor.pem"), certificado("servidor-chave.pem"))));
    let endereco = e.to_string();
    let mut c = Cliente::conectar_com(&endereco, Some(&certificado("autoridade.pem"))).unwrap();
    c.entrar("ana", SENHA).unwrap();
    assert_eq!(c.pedir(&Pedido::Projetos).unwrap(), json!([]));
    let erro = Cliente::conectar_com(&endereco, Some(&certificado("outra.pem"))).err().unwrap();
    assert!(erro.contains("certificado"), "{erro}");
    // quem fala sem TLS com um servidor com TLS não passa
    assert!(Cliente::conectar(&endereco).unwrap().entrar("ana", SENHA).is_err());
    let _ = std::fs::remove_dir_all(dados);
}

#[test]
fn quem_conecta_e_nao_entra_e_desligado_pelo_tempo() {
    let (dados, e) = ligar_com("tempo", |c| c.tempo_anonimo = Duration::from_millis(300));
    let mut c = TcpStream::connect(e).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let inicio = std::time::Instant::now();
    let mut b = [0u8; 8];
    assert_eq!(std::io::Read::read(&mut c, &mut b).unwrap(), 0, "o servidor fecha sozinho");
    assert!(inicio.elapsed() < Duration::from_secs(5));
    let _ = std::fs::remove_dir_all(dados);
}

/// B217: pela rede, quem assiste começa sem cópia, não consegue se autorizar e só o dono libera.
#[test]
fn ao_vivo_copia_so_com_a_permissao_do_dono() {
    use fenkra_servidor::protocolo::Camera;
    let (dados, e) = ligar("copia");
    let (mut ana, mut bia) = (como(e, "ana"), como(e, "bia"));
    ana.pedir(&Pedido::CriarProjeto { projeto: "Kart".into() }).unwrap();
    let v = ana.pedir(&Pedido::AoVivoCriar { projeto: "Kart".into() }).unwrap();
    let sessao = v["sessao"].as_str().unwrap().to_string();
    bia.pedir(&Pedido::AoVivoPedir { codigo: v["codigo"].as_str().unwrap().into() }).unwrap();
    ana.pedir(&Pedido::AoVivoResponder { sessao: sessao.clone(), usuario: "bia".into(), aceitar: true }).unwrap();
    let mut doc = Document::new("Placa");
    doc.props.custom.push(("Custo".into(), "120".into()));
    let camera = Camera { alvo: [0.; 3], yaw: 0., pitch: 0., dist: 100., ortho: false };
    let publicar = |versao| Pedido::AoVivoPublicar { sessao: sessao.clone(), camera, versao, documento: Some(doc.to_json()) };
    ana.pedir(&publicar(1)).unwrap();
    let r = bia.pedir(&Pedido::AoVivoVer { sessao: sessao.clone(), tenho: 0 }).unwrap();
    assert_eq!(r["copia"], false);
    let recebido = Document::from_json(r["documento"].as_str().unwrap()).expect("o enxuto ainda abre");
    assert_eq!(recebido.name, "Placa");
    assert!(recebido.props.custom.is_empty(), "propriedade própria não vai para quem só assiste");
    assert!(bia.pedir(&Pedido::AoVivoPermitirCopia { sessao: sessao.clone(), permitir: true }).is_err());
    ana.pedir(&Pedido::AoVivoPermitirCopia { sessao: sessao.clone(), permitir: true }).unwrap();
    ana.pedir(&publicar(2)).unwrap();
    let r = bia.pedir(&Pedido::AoVivoVer { sessao: sessao.clone(), tenho: 1 }).unwrap();
    assert_eq!(r["copia"], true);
    assert_eq!(Document::from_json(r["documento"].as_str().unwrap()).unwrap().props.custom.len(), 1);
    let _ = std::fs::remove_dir_all(dados);
}
