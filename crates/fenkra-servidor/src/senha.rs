// SPDX-License-Identifier: LGPL-2.1-or-later
//! Hash de senha com Argon2id. O sal vem do sistema e fica gravado, com o custo, no próprio texto
//! (formato PHC), então dá para aumentar o custo sem perder as senhas antigas.

use argon2::{Algorithm, Argon2, Params, PasswordHash, PasswordHasher, PasswordVerifier, Version};

/// Custo do hash.
#[derive(Clone, Copy, Debug)]
pub struct Custo {
    pub memoria_kib: u32,
    pub voltas: u32,
}

impl Default for Custo {
    /// 19 MiB e 2 voltas, os valores padrão da biblioteca
    fn default() -> Self {
        Custo { memoria_kib: Params::DEFAULT_M_COST, voltas: Params::DEFAULT_T_COST }
    }
}

pub const SENHA_MINIMA: usize = 10;
const SENHA_MAXIMA: usize = 1024;
/// teto ao conferir: um arquivo adulterado não pode pedir memória ou tempo sem limite
const MEMORIA_MAXIMA_KIB: u32 = 256 * 1024;
const VOLTAS_MAXIMAS: u32 = 10;

/// Texto a guardar: `$argon2id$v=19$m=…,t=…,p=1$sal$hash`.
pub fn gerar(senha: &str, custo: Custo) -> Result<String, String> {
    if senha.chars().count() < SENHA_MINIMA || senha.len() > SENHA_MAXIMA {
        return Err(format!("a senha precisa ter pelo menos {SENHA_MINIMA} caracteres"));
    }
    let params = Params::new(custo.memoria_kib, custo.voltas, 1, None).map_err(|e| format!("custo inválido: {e}"))?;
    let hash = Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password(senha.as_bytes())
        .map_err(|e| format!("não consegui gerar o hash da senha: {e}"))?;
    Ok(hash.to_string())
}

pub fn conferir(senha: &str, guardado: &str) -> bool {
    let Ok(hash) = PasswordHash::new(guardado) else { return false };
    let Ok(p) = Params::try_from(&hash) else { return false };
    if hash.algorithm.as_str() != "argon2id"
        || p.m_cost() > MEMORIA_MAXIMA_KIB
        || p.t_cost() > VOLTAS_MAXIMAS
        || p.p_cost() > 4
        || senha.len() > SENHA_MAXIMA
    {
        return false;
    }
    // custo e sal vêm do texto guardado; a biblioteca compara em tempo constante
    Argon2::default().verify_password(senha.as_bytes(), &hash).is_ok()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn hash_tem_sal_confere_e_nao_contem_a_senha() {
        let c = Custo { memoria_kib: 64, voltas: 1 };
        let a = gerar("cavalo-bateria-grampo", c).unwrap();
        let b = gerar("cavalo-bateria-grampo", c).unwrap();
        assert_ne!(a, b, "sal diferente a cada vez");
        assert!(a.starts_with("$argon2id$v=19$m=64,t=1,p=1$"), "{a}");
        assert!(conferir("cavalo-bateria-grampo", &a));
        assert!(!conferir("cavalo-bateria-grampa", &a));
        assert!(!a.contains("cavalo"));
        assert!(gerar("curta", c).is_err());
        assert!(!conferir("cavalo-bateria-grampo", &a.replace("m=64", "m=999999999")));
        assert!(!conferir("x", "lixo"));
    }
}
