// SPDX-License-Identifier: LGPL-2.1-or-later
//! O que sai num arquivo para fora não leva o caminho da máquina (B156). Um caminho absoluto quase
//! sempre traz o nome do usuário do computador; aqui sobra só o nome do arquivo.

use serde_json::{json, Value};

/// Onde começa um caminho absoluto a partir de `i`: unidade (`C:/`), rede (`\\\\`) ou pasta pessoal.
fn comeca(s: &str, i: usize) -> bool {
    let r = &s.as_bytes()[i..];
    if i > 0 && s.as_bytes()[i - 1].is_ascii_alphanumeric() {
        return false;
    }
    let sep = |b: Option<&u8>| matches!(b, Some(b'/' | b'\\'));
    (r[0].is_ascii_alphabetic() && r.get(1) == Some(&b':') && sep(r.get(2))) || r.starts_with(b"\\\\") || ["/home/", "/Users/", "/root/", "/tmp/", "/var/", "/mnt/", "/media/"].iter().any(|p| r.starts_with(p.as_bytes()))
}

/// Tira a pasta de todo caminho absoluto dentro de um texto: `C:/Users/x/peca.fkp: erro` vira
/// `peca.fkp: erro`.
pub fn sem_caminhos(texto: &str) -> String {
    let mut out = String::with_capacity(texto.len());
    let mut i = 0;
    while i < texto.len() {
        if !comeca(texto, i) {
            let c = texto[i..].chars().next().unwrap_or(' ');
            out.push(c);
            i += c.len_utf8();
            continue;
        }
        // o dois-pontos da unidade é o segundo byte; dali em diante, dois-pontos já é o fim do caminho
        let fim = texto.bytes().enumerate().skip(i + 2).find(|(_, b)| b"'\"<>|\n;:".contains(b)).map_or(texto.len(), |(k, _)| k);
        let trecho = &texto[i..fim];
        out.push_str(trecho.rfind(['/', '\\']).map_or(trecho, |k| &trecho[k + 1..]));
        i = fim;
    }
    out
}

/// Nome público de um arquivo: o relativo à montagem fica como está; o absoluto vira o nome com um código
/// curto da pasta, para dois arquivos de mesmo nome continuarem diferentes.
pub fn arquivo_publico(a: &str) -> String {
    if a.is_empty() || !(comeca(a, 0) || a.starts_with('/')) {
        return a.to_string();
    }
    let corte = a.rfind(['/', '\\']).map_or(0, |k| k + 1);
    format!("fora-{}/{}", &blake3::hash(a[..corte].as_bytes()).to_hex()[..8], &a[corte..])
}

/// Aplica [`arquivo_publico`] a toda chave `arquivo` e [`sem_caminhos`] aos avisos do manifesto.
pub fn limpar(m: &mut Value) {
    fn descer(v: &mut Value) {
        match v {
            Value::Object(o) => {
                for (k, x) in o.iter_mut() {
                    match x.as_str() {
                        Some(s) if k == "arquivo" => *x = json!(arquivo_publico(s)),
                        _ => descer(x),
                    }
                }
            }
            Value::Array(l) => l.iter_mut().for_each(descer),
            _ => {}
        }
    }
    descer(m);
    for a in m["avisos"].as_array_mut().into_iter().flatten() {
        if let Some(t) = a.as_str() {
            *a = json!(sem_caminhos(t));
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn caminho_absoluto_vira_nome_e_o_resto_do_texto_fica() {
        assert_eq!(sem_caminhos("'Tampa' ficou de fora: C:\\Users\\Fulano de Tal\\obra\\tampa.fkp: não abre"), "'Tampa' ficou de fora: tampa.fkp: não abre");
        assert_eq!(sem_caminhos("veja D:/obra/ação/x.fka"), "veja x.fka");
        assert_eq!(sem_caminhos("\\\\servidor\\fulano\\p.fkp"), "p.fkp");
        assert_eq!(sem_caminhos("de /home/fulano/p.fkp"), "de p.fkp");
        for igual in ["sub/peca.fkp: erro", "escala 1:2 e/ou 3", "https://exemplo.org/a", "maçã", ""] {
            assert_eq!(sem_caminhos(igual), igual);
        }
    }

    #[test]
    fn arquivo_de_fora_perde_a_pasta_e_dois_iguais_continuam_diferentes() {
        assert_eq!(arquivo_publico("sub/peca.fkp#M8"), "sub/peca.fkp#M8");
        assert_eq!(arquivo_publico("../lib/peca.fkp"), "../lib/peca.fkp");
        let (a, b) = (arquivo_publico("C:/Users/Fulano/a/p.fkp"), arquivo_publico("C:/Users/Fulano/b/p.fkp"));
        assert!(a.ends_with("/p.fkp") && a.starts_with("fora-") && !a.contains("Fulano"), "{a}");
        assert_ne!(a, b);
        let mut m = json!({"arvore": [{"arquivo": "C:/Users/Fulano/a/p.fkp"}], "lista": [{"arquivo": "C:/Users/Fulano/a/p.fkp"}], "avisos": ["C:/Users/Fulano/x.fkp: erro"]});
        limpar(&mut m);
        assert_eq!(m["arvore"][0]["arquivo"], m["lista"][0]["arquivo"], "a lista continua achando a peça");
        assert!(!m.to_string().contains("Fulano"));
    }
}
