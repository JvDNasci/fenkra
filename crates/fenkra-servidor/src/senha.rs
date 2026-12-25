// SPDX-License-Identifier: LGPL-2.1-or-later
//! Hash de senha com custo de memória: construção "Balloon" (Boneh, Corrigan-Gibbs e Schechter,
//! 2016) sobre BLAKE3, com sal aleatório. Cada tentativa de adivinhação custa a mesma memória e o
//! mesmo tempo que o servidor paga; a senha nunca é gravada.

/// Custo do hash. Fica gravado no próprio hash, então dá para aumentar sem perder as senhas antigas.
#[derive(Clone, Copy, Debug)]
pub struct Custo {
    /// blocos de 32 bytes mantidos na memória
    pub blocos: usize,
    pub voltas: u32,
}

impl Default for Custo {
    /// 8 MiB e 3 voltas
    fn default() -> Self {
        Custo { blocos: 1 << 18, voltas: 3 }
    }
}

const ROTULO: &str = "balloon-blake3";
const VIZINHOS: u64 = 3;
pub const SENHA_MINIMA: usize = 10;
const SENHA_MAXIMA: usize = 1024;

fn h(partes: &[&[u8]]) -> [u8; 32] {
    let mut x = blake3::Hasher::new();
    for p in partes {
        x.update(&(p.len() as u64).to_le_bytes());
        x.update(p);
    }
    *x.finalize().as_bytes()
}

fn balloon(senha: &[u8], sal: &[u8], custo: Custo) -> [u8; 32] {
    let n = custo.blocos.max(2);
    let mut contador = 0u64;
    let mut proximo = || {
        contador += 1;
        contador.to_le_bytes()
    };
    let mut b: Vec<[u8; 32]> = Vec::with_capacity(n);
    b.push(h(&[&proximo(), senha, sal]));
    for m in 1..n {
        let anterior = b[m - 1];
        b.push(h(&[&proximo(), &anterior]));
    }
    for t in 0..custo.voltas {
        for m in 0..n {
            let anterior = b[(m + n - 1) % n];
            b[m] = h(&[&proximo(), &anterior, &b[m]]);
            for i in 0..VIZINHOS {
                let indice = h(&[&t.to_le_bytes(), &(m as u64).to_le_bytes(), &i.to_le_bytes()]);
                let sorteio = h(&[&proximo(), sal, &indice]);
                let mut oito = [0u8; 8];
                oito.copy_from_slice(&sorteio[..8]);
                let outro = (u64::from_le_bytes(oito) % n as u64) as usize;
                b[m] = h(&[&proximo(), &b[m], &b[outro]]);
            }
        }
    }
    b[n - 1]
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn de_hex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 || !s.is_ascii() {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

/// Texto a guardar: `balloon-blake3$blocos$voltas$sal$hash`.
pub fn gerar(senha: &str, custo: Custo) -> Result<String, String> {
    if senha.chars().count() < SENHA_MINIMA || senha.len() > SENHA_MAXIMA {
        return Err(format!("a senha precisa ter pelo menos {SENHA_MINIMA} caracteres"));
    }
    let mut sal = [0u8; 16];
    getrandom::fill(&mut sal).map_err(|e| format!("o sistema não forneceu número aleatório: {e}"))?;
    let resumo = balloon(senha.as_bytes(), &sal, custo);
    Ok(format!("{ROTULO}${}${}${}${}", custo.blocos, custo.voltas, hex(&sal), hex(&resumo)))
}

pub fn conferir(senha: &str, guardado: &str) -> bool {
    let p: Vec<&str> = guardado.split('$').collect();
    let [rotulo, blocos, voltas, sal, resumo] = p[..] else { return false };
    let (Ok(blocos), Ok(voltas), Some(sal), Ok(resumo)) =
        (blocos.parse::<usize>(), voltas.parse::<u32>(), de_hex(sal), blake3::Hash::from_hex(resumo))
    else {
        return false;
    };
    // um arquivo adulterado não pode pedir memória ou tempo sem limite
    if rotulo != ROTULO || blocos > 1 << 20 || voltas > 10 || senha.len() > SENHA_MAXIMA {
        return false;
    }
    // a comparação de `blake3::Hash` leva o mesmo tempo acerte ou erre
    blake3::Hash::from_bytes(balloon(senha.as_bytes(), &sal, Custo { blocos, voltas })) == resumo
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn hash_tem_sal_confere_e_nao_contem_a_senha() {
        let c = Custo { blocos: 64, voltas: 1 };
        let a = gerar("cavalo-bateria-grampo", c).unwrap();
        let b = gerar("cavalo-bateria-grampo", c).unwrap();
        assert_ne!(a, b, "sal diferente a cada vez");
        assert!(conferir("cavalo-bateria-grampo", &a));
        assert!(!conferir("cavalo-bateria-grampa", &a));
        assert!(!a.contains("cavalo"));
        assert!(gerar("curta", c).is_err());
        assert!(!conferir("x", "balloon-blake3$999999999$1$00$00"));
    }
}
