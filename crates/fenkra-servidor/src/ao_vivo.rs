// SPDX-License-Identifier: LGPL-2.1-or-later
//! Sessão ao vivo só para assistir (B217). Nada é gravado em disco: a sessão vive na memória do
//! servidor e acaba quando o dono encerra ou some.
//!
//! Consentimento dos dois lados: o dono gera um código, o convidado o digita e **pede** para entrar, e
//! só entra quando o dono aceita. Antes disso o convidado não recebe nada do modelo. O código vale
//! uma vez e expira. Trafegam a câmera e o documento (não a tela).

use crate::protocolo::Camera;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const VALIDADE_CODIGO: Duration = Duration::from_secs(600);
/// sem notícia por este tempo, o dono encerra a sessão e o convidado sai
const SILENCIO: Duration = Duration::from_secs(60);
const SESSOES_MAXIMAS: usize = 32;
const CONVIDADOS_MAXIMOS: usize = 16;
const CONVERSA_MAXIMA: usize = 100;
const FALA_MAXIMA: usize = 500;
/// sem 0, O, 1 e I, que se confundem ao ditar
const LETRAS: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const ENCERRADA: &str = "a sessão foi encerrada ou você não faz parte dela";

struct Membro {
    nome: String,
    aceito: bool,
    visto: Instant,
}

struct Sessao {
    projeto: String,
    anfitriao: String,
    visto: Instant,
    /// só o resumo do código, e quando ele foi gerado
    codigo: Option<(blake3::Hash, Instant)>,
    membros: Vec<Membro>,
    camera: Option<Camera>,
    versao: u64,
    documento: Option<String>,
    /// o dono deixa quem assiste salvar e exportar; desligado até ele ligar
    copia: bool,
    /// B218: convidado que está com o controle da câmera, e a câmera dele
    controle: Option<String>,
    camera_controle: Option<Camera>,
    pede_controle: Option<String>,
    conversa: Vec<(String, String)>,
}

#[derive(Default)]
pub struct AoVivo {
    sessoes: HashMap<String, Sessao>,
}

fn aleatorio<const N: usize>() -> Result<[u8; N], String> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(|e| format!("o sistema não forneceu número aleatório: {e}"))?;
    Ok(b)
}

/// Partes do documento que não mudam o que se vê no 3D: quem só assiste não as recebe.
const FORA_DE_QUEM_ASSISTE: [&str; 6] = ["origem", "estudos", "escoamento", "cam", "requisitos", "carbono"];

/// O documento sem o que assistir não precisa. A receita e a geometria continuam: sem elas o convidado
/// não recalcula a peça, e por isso o servidor não tem como impedir que alguém as extraia por fora.
fn so_para_ver(documento: String) -> String {
    let Ok(Value::Object(mut d)) = serde_json::from_str::<Value>(&documento) else { return documento };
    for campo in FORA_DE_QUEM_ASSISTE {
        d.remove(campo);
    }
    if let Some(p) = d.get_mut("props").and_then(Value::as_object_mut) {
        if p.contains_key("custom") {
            p.insert("custom".into(), json!([]));
        }
    }
    Value::Object(d).to_string()
}

fn novo_codigo() -> Result<String, String> {
    // 256 é múltiplo de 32: cada letra sai com a mesma chance
    Ok(aleatorio::<10>()?.iter().map(|b| LETRAS[usize::from(*b) % 32] as char).collect())
}

fn resumo(codigo: &str) -> blake3::Hash {
    blake3::hash(codigo.trim().to_uppercase().as_bytes())
}

impl AoVivo {
    fn limpar(&mut self, agora: Instant) {
        self.sessoes.retain(|_, s| agora.duration_since(s.visto) < SILENCIO);
        for s in self.sessoes.values_mut() {
            s.membros.retain(|m| agora.duration_since(m.visto) < SILENCIO);
            s.soltar_de_quem_saiu();
        }
    }

    /// Abre a sessão de `anfitriao` (encerra a anterior dele) e devolve (sessão, código).
    pub fn criar(&mut self, anfitriao: &str, projeto: &str, agora: Instant) -> Result<(String, String), String> {
        self.limpar(agora);
        self.sessoes.retain(|_, s| s.anfitriao != anfitriao);
        if self.sessoes.len() >= SESSOES_MAXIMAS {
            return Err("há sessões ao vivo demais neste servidor; tente mais tarde".into());
        }
        let id: String = aleatorio::<16>()?.iter().map(|b| format!("{b:02x}")).collect();
        let codigo = novo_codigo()?;
        self.sessoes.insert(
            id.clone(),
            Sessao {
                projeto: projeto.into(),
                anfitriao: anfitriao.into(),
                visto: agora,
                codigo: Some((resumo(&codigo), agora)),
                membros: Vec::new(),
                camera: None,
                versao: 0,
                documento: None,
                copia: false,
                controle: None,
                camera_controle: None,
                pede_controle: None,
                conversa: Vec::new(),
            },
        );
        Ok((id, codigo))
    }

    fn do_anfitriao(&mut self, id: &str, quem: &str, agora: Instant) -> Result<&mut Sessao, String> {
        self.limpar(agora);
        let s = self.sessoes.get_mut(id).filter(|s| s.anfitriao == quem).ok_or(ENCERRADA)?;
        s.visto = agora;
        Ok(s)
    }

    /// Código novo (o anterior deixa de valer).
    pub fn convidar(&mut self, id: &str, quem: &str, agora: Instant) -> Result<String, String> {
        let s = self.do_anfitriao(id, quem, agora)?;
        let codigo = novo_codigo()?;
        s.codigo = Some((resumo(&codigo), agora));
        Ok(codigo)
    }

    /// O convidado usa o código e fica esperando o aceite. `pode_ver` confere o acesso ao projeto.
    pub fn pedir(&mut self, codigo: &str, quem: &str, pode_ver: impl Fn(&str) -> bool, agora: Instant) -> Result<(String, String), String> {
        self.limpar(agora);
        let h = resumo(codigo);
        let (id, s) = self
            .sessoes
            .iter_mut()
            .find(|(_, s)| s.codigo.is_some_and(|(c, quando)| c == h && agora.duration_since(quando) < VALIDADE_CODIGO))
            .ok_or("código inválido ou vencido; peça um novo ao dono da sessão")?;
        if s.anfitriao == quem {
            return Err("este código é da sua própria sessão".into());
        }
        if !pode_ver(&s.projeto) {
            return Err("você não tem acesso ao projeto desta sessão".into());
        }
        if s.membros.len() >= CONVIDADOS_MAXIMOS {
            return Err("a sessão está cheia".into());
        }
        s.codigo = None;
        s.membros.retain(|m| m.nome != quem);
        s.membros.push(Membro { nome: quem.into(), aceito: false, visto: agora });
        Ok((id.clone(), s.anfitriao.clone()))
    }

    /// O dono aceita quem pediu, recusa, ou tira quem já está dentro.
    pub fn responder(&mut self, id: &str, quem: &str, usuario: &str, aceitar: bool, agora: Instant) -> Result<(), String> {
        let s = self.do_anfitriao(id, quem, agora)?;
        if aceitar {
            let m = s.membros.iter_mut().find(|m| m.nome == usuario).ok_or("essa pessoa não está esperando")?;
            m.aceito = true;
        } else {
            s.membros.retain(|m| m.nome != usuario);
            s.soltar_de_quem_saiu();
        }
        Ok(())
    }

    /// `documento` só precisa vir quando mudou (com `versao` maior).
    pub fn publicar(&mut self, id: &str, quem: &str, camera: Camera, versao: u64, documento: Option<String>, agora: Instant) -> Result<(), String> {
        let s = self.do_anfitriao(id, quem, agora)?;
        s.camera = Some(camera);
        if let Some(d) = documento {
            s.versao = versao;
            s.documento = Some(if s.copia { d } else { so_para_ver(d) });
        }
        Ok(())
    }

    /// Só o dono decide se quem assiste pode salvar e exportar uma cópia. Ao permitir, o programa dele
    /// publica a peça de novo, agora inteira. Ao proibir, o que já foi entregue não volta.
    pub fn permitir_copia(&mut self, id: &str, quem: &str, permitir: bool, agora: Instant) -> Result<(), String> {
        let s = self.do_anfitriao(id, quem, agora)?;
        s.copia = permitir;
        if !permitir {
            s.documento = s.documento.take().map(so_para_ver);
        }
        Ok(())
    }

    /// Estado da sessão para o dono ou o convidado. Quem ainda espera só sabe que está esperando.
    pub fn ver(&mut self, id: &str, quem: &str, tenho: u64, agora: Instant) -> Result<Value, String> {
        self.limpar(agora);
        let s = self.sessoes.get_mut(id).ok_or(ENCERRADA)?;
        let dono = s.anfitriao == quem;
        if dono {
            s.visto = agora;
        } else {
            let m = s.membros.iter_mut().find(|m| m.nome == quem).ok_or(ENCERRADA)?;
            m.visto = agora;
            if !m.aceito {
                return Ok(json!({ "estado": "aguardando" }));
            }
        }
        let dentro: Vec<&str> = s.membros.iter().filter(|m| m.aceito).map(|m| m.nome.as_str()).collect();
        let esperando: Vec<&str> = if dono { s.membros.iter().filter(|m| !m.aceito).map(|m| m.nome.as_str()).collect() } else { Vec::new() };
        let documento = if !dono && s.versao > tenho { s.documento.as_deref() } else { None };
        Ok(json!({
            "estado": "dentro", "anfitriao": s.anfitriao, "dentro": dentro, "esperando": esperando,
            "copia": s.copia, "camera": s.camera_controle.or(s.camera), "versao": s.versao, "documento": documento,
            "camera_controle": s.camera_controle, "controle": s.controle, "pede_controle": s.pede_controle, "conversa": s.conversa,
        }))
    }

    /// O dono encerra; o convidado só sai.
    pub fn sair(&mut self, id: &str, quem: &str, agora: Instant) {
        self.limpar(agora);
        if self.sessoes.get(id).is_some_and(|s| s.anfitriao == quem) {
            self.sessoes.remove(id);
        } else if let Some(s) = self.sessoes.get_mut(id) {
            s.membros.retain(|m| m.nome != quem);
            s.soltar_de_quem_saiu();
        }
    }

    /// Dono ou convidado já aceito.
    fn participante(&mut self, id: &str, quem: &str, agora: Instant) -> Result<&mut Sessao, String> {
        self.limpar(agora);
        let s = self.sessoes.get_mut(id).filter(|s| s.anfitriao == quem || s.aceito(quem)).ok_or(ENCERRADA)?;
        Ok(s)
    }

    /// Conversa por texto. Fica só na memória, com as últimas falas.
    pub fn falar(&mut self, id: &str, quem: &str, texto: &str, agora: Instant) -> Result<(), String> {
        let s = self.participante(id, quem, agora)?;
        let texto: String = texto.chars().filter(|c| !c.is_control()).take(FALA_MAXIMA).collect();
        if texto.trim().is_empty() {
            return Err("escreva a mensagem antes de enviar".into());
        }
        s.conversa.push((quem.into(), texto));
        if s.conversa.len() > CONVERSA_MAXIMA {
            s.conversa.remove(0);
        }
        Ok(())
    }

    /// O convidado pede o controle da câmera; só o dono concede.
    pub fn pedir_controle(&mut self, id: &str, quem: &str, agora: Instant) -> Result<(), String> {
        let s = self.participante(id, quem, agora)?;
        if s.anfitriao != quem {
            s.pede_controle = Some(quem.into());
        }
        Ok(())
    }

    /// O dono concede a alguém de dentro, ou retoma com `None`.
    pub fn controle(&mut self, id: &str, quem: &str, para: Option<String>, agora: Instant) -> Result<(), String> {
        let s = self.do_anfitriao(id, quem, agora)?;
        if para.as_deref().is_some_and(|p| !s.aceito(p)) {
            return Err("essa pessoa não está na sessão".into());
        }
        s.controle = para;
        s.camera_controle = None;
        s.pede_controle = None;
        Ok(())
    }

    /// Câmera de quem está com o controle. O controle é só do ponto de vista: nada edita a peça.
    pub fn mover(&mut self, id: &str, quem: &str, camera: Camera, agora: Instant) -> Result<(), String> {
        let s = self.participante(id, quem, agora)?;
        if s.controle.as_deref() != Some(quem) {
            return Err("o controle não está com você".into());
        }
        s.camera_controle = Some(camera);
        Ok(())
    }
}

impl Sessao {
    fn aceito(&self, quem: &str) -> bool {
        self.membros.iter().any(|m| m.aceito && m.nome == quem)
    }

    fn soltar_de_quem_saiu(&mut self) {
        if self.controle.as_deref().is_some_and(|c| !self.aceito(c)) {
            self.controle = None;
            self.camera_controle = None;
        }
        if self.pede_controle.as_deref().is_some_and(|c| !self.aceito(c)) {
            self.pede_controle = None;
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn camera() -> Camera {
        Camera { alvo: [1., 2., 3.], yaw: 0.5, pitch: 0.25, dist: 300., ortho: false }
    }

    #[test]
    fn so_entra_com_codigo_valido_e_aceite_e_encerrar_corta_na_hora() {
        let t = Instant::now();
        let mut v = AoVivo::default();
        let (id, codigo) = v.criar("ana", "Kart", t).unwrap();
        assert!(v.pedir("ERRADO0000", "bia", |_| true, t).is_err());
        assert!(v.pedir(&codigo, "bia", |_| false, t).is_err(), "sem acesso ao projeto");
        v.publicar(&id, "ana", camera(), 1, Some("modelo".into()), t).unwrap();
        v.pedir(&codigo, "bia", |_| true, t).unwrap();
        assert!(v.pedir(&codigo, "caio", |_| true, t).is_err(), "o código vale uma vez");
        // sem aceite não vem nada do modelo
        assert_eq!(v.ver(&id, "bia", 0, t).unwrap(), json!({ "estado": "aguardando" }));
        assert!(v.responder(&id, "bia", "bia", true, t).is_err(), "convidado não se aceita");
        v.responder(&id, "ana", "bia", true, t).unwrap();
        let r = v.ver(&id, "bia", 0, t).unwrap();
        assert_eq!(r["documento"], "modelo");
        assert_eq!(v.ver(&id, "bia", 1, t).unwrap()["documento"], Value::Null);
        assert!(v.publicar(&id, "bia", camera(), 2, Some("x".into()), t).is_err());
        v.sair(&id, "ana", t);
        assert!(v.ver(&id, "bia", 1, t).is_err());
    }

    #[test]
    fn controle_so_com_concessao_do_dono_e_conversa_so_de_dentro() {
        let t = Instant::now();
        let mut v = AoVivo::default();
        let (id, codigo) = v.criar("ana", "Kart", t).unwrap();
        v.pedir(&codigo, "bia", |_| true, t).unwrap();
        assert!(v.falar(&id, "bia", "oi", t).is_err(), "antes do aceite não fala");
        v.responder(&id, "ana", "bia", true, t).unwrap();
        v.publicar(&id, "ana", camera(), 1, None, t).unwrap();
        let outra = Camera { yaw: 2.0, ..camera() };
        assert!(v.mover(&id, "bia", outra, t).is_err());
        v.pedir_controle(&id, "bia", t).unwrap();
        assert!(v.controle(&id, "bia", Some("bia".into()), t).is_err(), "só o dono concede");
        v.controle(&id, "ana", Some("bia".into()), t).unwrap();
        v.mover(&id, "bia", outra, t).unwrap();
        assert_eq!(v.ver(&id, "ana", 0, t).unwrap()["camera"]["yaw"], 2.0);
        v.falar(&id, "bia", "olha este furo", t).unwrap();
        assert_eq!(v.ver(&id, "ana", 0, t).unwrap()["conversa"][0][1], "olha este furo");
        v.controle(&id, "ana", None, t).unwrap();
        assert!(v.mover(&id, "bia", outra, t).is_err());
        v.sair(&id, "bia", t);
        assert!(v.falar(&id, "bia", "oi", t).is_err());
    }

    #[test]
    fn copia_nasce_bloqueada_so_o_dono_muda_e_sem_ela_o_documento_vai_enxuto() {
        let t = Instant::now();
        let mut v = AoVivo::default();
        let (id, codigo) = v.criar("ana", "Kart", t).unwrap();
        v.pedir(&codigo, "bia", |_| true, t).unwrap();
        v.responder(&id, "ana", "bia", true, t).unwrap();
        let peca = json!({ "name": "Placa", "props": { "pn": "P1", "custom": [["Custo", "120"]] }, "estudos": [1], "cam": {}, "features": [7] }).to_string();
        v.publicar(&id, "ana", camera(), 1, Some(peca.clone()), t).unwrap();
        let r = v.ver(&id, "bia", 0, t).unwrap();
        assert_eq!(r["copia"], false, "desligada por padrão");
        let d: Value = serde_json::from_str(r["documento"].as_str().unwrap()).unwrap();
        assert_eq!(d, json!({ "name": "Placa", "props": { "pn": "P1", "custom": [] }, "features": [7] }));
        assert!(v.permitir_copia(&id, "bia", true, t).is_err(), "convidado não se autoriza");
        assert_eq!(v.ver(&id, "bia", 1, t).unwrap()["copia"], false);
        v.permitir_copia(&id, "ana", true, t).unwrap();
        v.publicar(&id, "ana", camera(), 2, Some(peca.clone()), t).unwrap();
        let r = v.ver(&id, "bia", 1, t).unwrap();
        assert_eq!((&r["copia"], r["documento"].as_str()), (&json!(true), Some(peca.as_str())), "permitida: inteiro");
        v.permitir_copia(&id, "ana", false, t).unwrap();
        let r = v.ver(&id, "bia", 1, t).unwrap();
        assert_eq!(r["copia"], false);
        assert!(!r["documento"].as_str().unwrap().contains("Custo"), "quem chega depois recebe o enxuto");
    }

    #[test]
    fn codigo_vence_e_sessao_sem_dono_acaba() {
        let t = Instant::now();
        let mut v = AoVivo::default();
        let (id, codigo) = v.criar("ana", "Kart", t).unwrap();
        // o dono segue presente, mas o código passou do prazo
        let mut agora = t;
        while agora.duration_since(t) < VALIDADE_CODIGO {
            agora += SILENCIO / 2;
            v.ver(&id, "ana", 0, agora).unwrap();
        }
        assert!(v.pedir(&codigo, "bia", |_| true, agora).is_err());
        assert!(v.ver(&id, "ana", 0, agora + SILENCIO).is_err());
    }
}
