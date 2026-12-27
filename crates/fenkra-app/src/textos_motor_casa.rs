// SPDX-License-Identifier: LGPL-2.1-or-later
//! Casa a mensagem pronta de um motor com o modelo em português de `textos_motor*.rs` e devolve o
//! inglês com os mesmos valores. Os motores não sabem do idioma: a mensagem chega já formatada.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

use crate::i18n::{english, tem_traducao, tr};

/// Mensagem dentro de mensagem: até onde os valores capturados são traduzidos de novo.
const FUNDO: u8 = 4;
/// Teto do cache, para valores que mudam a cada quadro não crescerem sem parar.
const CACHE: usize = 2000;

struct Modelo {
    /// pedaços fixos; há um a mais que os valores
    fixos: Vec<&'static str>,
    /// número de cada valor, na ordem em que aparece no português
    ordem: Vec<usize>,
    en: &'static str,
    peso: usize,
}

struct Indice {
    /// modelos que começam com texto fixo, pelo primeiro byte dele
    por_inicio: HashMap<u8, Vec<Modelo>>,
    /// modelos que começam por um valor
    soltos: Vec<Modelo>,
}

/// Separa `"a {0} b {1}"` em pedaços fixos e números.
fn partes(s: &str) -> (Vec<&str>, Vec<usize>) {
    let (mut fixos, mut nums) = (vec![], vec![]);
    let (mut ini, mut i) = (0, 0);
    while let Some(a) = s[i..].find('{').map(|p| p + i) {
        let digitos = s[a + 1..].bytes().take_while(u8::is_ascii_digit).count();
        let f = a + 1 + digitos;
        if digitos > 0 && s.as_bytes().get(f) == Some(&b'}') {
            fixos.push(&s[ini..a]);
            nums.push(s[a + 1..f].parse().unwrap_or(0));
            ini = f + 1;
            i = f + 1;
        } else {
            i = a + 1;
        }
    }
    fixos.push(&s[ini..]);
    (fixos, nums)
}

fn indice() -> &'static Indice {
    static I: OnceLock<Indice> = OnceLock::new();
    I.get_or_init(|| {
        let mut idx = Indice { por_inicio: HashMap::new(), soltos: vec![] };
        for (pt, en) in crate::textos_motor::todas() {
            let (fixos, ordem) = partes(pt);
            // quase sem texto fixo, o modelo casaria com qualquer coisa
            if ordem.is_empty() || fixos.iter().flat_map(|f| f.chars()).filter(|c| c.is_alphabetic()).count() < 2 {
                continue;
            }
            let peso = fixos.iter().map(|f| f.len()).sum();
            let m = Modelo { fixos, ordem, en, peso };
            match m.fixos[0].bytes().next() {
                Some(b) => idx.por_inicio.entry(b).or_default().push(m),
                None => idx.soltos.push(m),
            }
        }
        for v in idx.por_inicio.values_mut() {
            v.sort_by(|a, b| b.peso.cmp(&a.peso));
        }
        idx.soltos.sort_by(|a, b| b.peso.cmp(&a.peso));
        idx
    })
}

/// Valores de `s` se o modelo casa do começo ao fim.
fn casar<'a>(m: &Modelo, s: &'a str) -> Option<Vec<&'a str>> {
    let n = m.ordem.len();
    let mut resto = s.strip_prefix(m.fixos[0])?.strip_suffix(m.fixos[n])?;
    let mut valores = Vec::with_capacity(n);
    for f in &m.fixos[1..n] {
        let p = resto.find(f)?;
        valores.push(&resto[..p]);
        resto = &resto[p + f.len()..];
    }
    valores.push(resto);
    Some(valores)
}

fn por_modelo(s: &str, fundo: u8) -> Option<String> {
    let idx = indice();
    let achar = |v: &'static [Modelo]| v.iter().find_map(|m| casar(m, s).map(|c| (m, c)));
    let a = s.bytes().next().and_then(|b| idx.por_inicio.get(&b)).and_then(|v| achar(v));
    let b = achar(&idx.soltos);
    let (m, valores) = match (a, b) {
        (Some(a), Some(b)) => {
            if b.0.peso > a.0.peso {
                b
            } else {
                a
            }
        }
        (a, b) => a.or(b)?,
    };
    let (fixos, nums) = partes(m.en);
    let mut out = fixos[0].to_string();
    for (i, num) in nums.iter().enumerate() {
        if let Some(v) = m.ordem.iter().position(|x| x == num).map(|p| valores[p]) {
            out.push_str(&traduzir(v, fundo + 1));
        }
        out.push_str(fixos[i + 1]);
    }
    Some(out)
}

fn traduzir(s: &str, fundo: u8) -> Cow<'_, str> {
    if tem_traducao(s) {
        return Cow::Borrowed(tr(s));
    }
    if fundo >= FUNDO || !s.chars().any(char::is_alphabetic) {
        return Cow::Borrowed(s);
    }
    if let Some(t) = por_modelo(s, fundo) {
        return Cow::Owned(t);
    }
    // avisos juntados pelo motor ou pela tela: cada parte é uma mensagem
    for sep in ["\n", "; ", ": "] {
        if let Some((a, b)) = s.split_once(sep) {
            let (ta, tb) = (traduzir(a, fundo + 1), traduzir(b, fundo + 1));
            if ta != a || tb != b {
                return Cow::Owned(format!("{ta}{sep}{tb}"));
            }
        }
    }
    Cow::Borrowed(s)
}

/// Mensagem de motor no idioma da tela. Sem tradução conhecida, devolve o original.
pub fn tr_msg(s: &str) -> Cow<'_, str> {
    if !english() {
        return Cow::Borrowed(s);
    }
    thread_local! { static VISTAS: RefCell<HashMap<String, String>> = RefCell::default(); }
    if let Some(t) = VISTAS.with(|c| c.borrow().get(s).cloned()) {
        return if t == s { Cow::Borrowed(s) } else { Cow::Owned(t) };
    }
    let t = traduzir(s, 0);
    VISTAS.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() >= CACHE {
            c.clear();
        }
        c.insert(s.to_string(), t.to_string());
    });
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::set_english;
    use std::path::Path;

    fn em_ingles(s: &str) -> String {
        set_english(true);
        let t = tr_msg(s).into_owned();
        set_english(false);
        t
    }

    #[test]
    fn um_e_dois_valores() {
        assert_eq!(em_ingles("já está no corpo C7"), "already in body C7");
        assert_eq!(em_ingles("não consegui gravar a.txt: acesso negado"), "could not write a.txt: acesso negado");
        set_english(false);
        assert_eq!(tr_msg("já está no corpo C7"), "já está no corpo C7");
    }

    #[test]
    fn mensagem_dentro_de_mensagem() {
        assert_eq!(em_ingles("tabela de projeto: aspas abertas sem fechar"), "design table: unclosed quotes");
    }

    #[test]
    fn so_casa_do_comeco_ao_fim() {
        let (fixos, ordem) = partes("o corpo {0} não tem sólido");
        let m = Modelo { fixos, ordem, en: "", peso: 0 };
        assert_eq!(casar(&m, "o corpo A não tem sólido"), Some(vec!["A"]));
        assert_eq!(casar(&m, "veja: o corpo A não tem sólido"), None);
        assert_eq!(casar(&m, "o corpo A não tem sólido ainda"), None);
    }

    #[test]
    fn os_dois_lados_tem_os_mesmos_numeros() {
        for (pt, en) in crate::textos_motor::todas() {
            let (mut a, mut b) = (partes(pt).1, partes(en).1);
            a.sort_unstable();
            b.sort_unstable();
            assert_eq!(a, b, "{pt}");
        }
    }

    // ---- leitura dos fontes dos motores ----

    /// Literais (posição, valor) e o código sem comentários nem conteúdo de textos.
    fn ler(s: &str) -> (Vec<(usize, String)>, Vec<u8>) {
        let b = s.as_bytes();
        let mut code = b.to_vec();
        let mut textos = vec![];
        let apagar = |code: &mut Vec<u8>, a: usize, f: usize| {
            for c in &mut code[a..f] {
                if *c != b'\n' {
                    *c = b' ';
                }
            }
        };
        let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
        let mut i = 0;
        while i < b.len() {
            let hashes = if b[i] == b'r' { b[i + 1..].iter().take_while(|c| **c == b'#').count() } else { 0 };
            if b[i..].starts_with(b"//") {
                let f = s[i..].find('\n').map_or(b.len(), |p| i + p);
                apagar(&mut code, i, f);
                i = f;
            } else if b[i..].starts_with(b"/*") {
                let (mut d, mut j) = (1, i + 2);
                while j < b.len() && d > 0 {
                    if b[j..].starts_with(b"/*") {
                        d += 1;
                        j += 2;
                    } else if b[j..].starts_with(b"*/") {
                        d -= 1;
                        j += 2;
                    } else {
                        j += 1;
                    }
                }
                apagar(&mut code, i, j);
                i = j;
            } else if b[i] == b'r' && b.get(i + 1 + hashes) == Some(&b'"') && (i == 0 || !ident(b[i - 1]) || b[i - 1] == b'b') {
                let ini = i + 2 + hashes;
                let fecho = format!("\"{}", "#".repeat(hashes));
                let f = s[ini..].find(&fecho).map_or(b.len(), |p| ini + p);
                textos.push((i, s[ini..f].to_string()));
                apagar(&mut code, i, f + fecho.len());
                i = f + fecho.len();
            } else if b[i] == b'"' {
                let mut v = String::new();
                let mut it = s[i + 1..].char_indices().peekable();
                let mut fim = b.len();
                while let Some((p, c)) = it.next() {
                    match c {
                        '"' => {
                            fim = i + 1 + p;
                            break;
                        }
                        '\\' => match it.next().map(|x| x.1) {
                            Some('\n' | '\r') => while it.next_if(|x| x.1.is_whitespace()).is_some() {},
                            Some('n') => v.push('\n'),
                            Some('t') => v.push('\t'),
                            Some('r') => v.push('\r'),
                            Some('0') => v.push('\0'),
                            Some('u') => {
                                let hexa: String = it.by_ref().map(|x| x.1).take_while(|c| *c != '}').filter(|c| *c != '{').collect();
                                v.extend(u32::from_str_radix(&hexa, 16).ok().and_then(char::from_u32));
                            }
                            Some(o) => v.push(o),
                            None => {}
                        },
                        c => v.push(c),
                    }
                }
                textos.push((i, v));
                apagar(&mut code, i + 1, fim);
                i = fim + 1;
            } else if b[i] == b'\'' {
                // caractere literal (pode ser '"'); o resto é tempo de vida
                let mut it = s[i + 1..].char_indices();
                let f = match it.next() {
                    Some((_, '\\')) => s.get(i + 3..).and_then(|r| r.find('\'')).map(|p| i + 4 + p),
                    Some((_, c)) => (b.get(i + 1 + c.len_utf8()) == Some(&b'\'')).then(|| i + 2 + c.len_utf8()),
                    None => None,
                };
                match f {
                    Some(f) => {
                        apagar(&mut code, i, f);
                        i = f;
                    }
                    None => i += 1,
                }
            } else {
                i += 1;
            }
        }
        (textos, code)
    }

    fn blocos_de_teste(code: &[u8]) -> Vec<(usize, usize)> {
        let mut r = vec![];
        for marca in ["#[cfg(test)]", "#[cfg(all(test", "#[test]"] {
            for (ini, _) in code.windows(marca.len()).enumerate().filter(|(_, w)| *w == marca.as_bytes()) {
                let mut k = ini + marca.len();
                while k < code.len() && code[k] != b'{' && code[k] != b';' {
                    k += 1;
                }
                if code.get(k) == Some(&b'{') {
                    let mut d = 0;
                    while k < code.len() {
                        d += match code[k] {
                            b'{' => 1,
                            b'}' => -1,
                            _ => 0,
                        };
                        k += 1;
                        if d == 0 {
                            break;
                        }
                    }
                }
                r.push((ini, k));
            }
        }
        r
    }

    /// O modelo como está na tabela: cada marcador vira `{n}` na ordem.
    fn modelo(v: &str) -> String {
        let (mut out, mut n, mut resto) = (String::new(), 0, v);
        while let Some(c) = resto.chars().next() {
            if resto.starts_with("{{") || resto.starts_with("}}") {
                out.push(c);
                resto = &resto[2..];
                continue;
            }
            if c == '{' {
                if let Some(f) = resto[1..].find(['{', '}']).map(|p| p + 1).filter(|f| resto.as_bytes()[*f] == b'}') {
                    out.push_str(&format!("{{{n}}}"));
                    n += 1;
                    resto = &resto[f + 1..];
                    continue;
                }
            }
            out.push(c);
            resto = &resto[c.len_utf8()..];
        }
        out
    }

    /// Parece uma frase em português (e não um identificador ou formato).
    fn parece_mensagem(v: &str) -> bool {
        const PALAVRAS: &[&str] = &[
            "o", "a", "os", "as", "um", "uma", "de", "do", "da", "dos", "das", "que", "com", "sem", "para", "não", "em", "no", "na", "ou", "se", "é", "foi", "precisa", "escolha", "entre", "mais", "já", "pelo", "pela", "há",
        ];
        let (mut limpo, mut resto) = (String::new(), v);
        while let Some(a) = resto.find('{') {
            match resto[a + 1..].find(['{', '}']).map(|p| a + 1 + p) {
                Some(f) if resto.as_bytes()[f] == b'}' => {
                    limpo.push_str(&resto[..a]);
                    limpo.push(' ');
                    resto = &resto[f + 1..];
                }
                _ => {
                    limpo.push_str(&resto[..a + 1]);
                    resto = &resto[a + 1..];
                }
            }
        }
        limpo.push_str(resto);
        let t = limpo.trim().to_lowercase();
        let letras: Vec<char> = t.chars().collect();
        t.contains(' ') && letras.windows(2).any(|w| w[0].is_alphabetic() && w[1].is_alphabetic()) && (t.chars().any(|c| "ãáâàéêíóôõúç".contains(c)) || t.split(|c: char| !(c.is_alphanumeric() || c == '_')).any(|p| PALAVRAS.contains(&p)))
    }

    /// Texto de `expect`, `assert`, `println` e de atributo não chega à tela; o de `#[error]` chega.
    fn fora_da_tela(antes: &str) -> bool {
        let a = antes.trim_end();
        if a.rfind("#[").is_some_and(|p| !a[p..].contains(']')) {
            return !a.ends_with("#[error(");
        }
        let a = a.strip_suffix('(').unwrap_or(a).trim_end();
        [
            "expect",
            "expect_err",
            "panic!",
            "unreachable!",
            "print!",
            "println!",
            "eprint!",
            "eprintln!",
            "todo!",
            "unimplemented!",
            "debug!",
            "trace!",
            "info!",
            "warn!",
            "error!",
            "assert!",
            "assert_eq!",
            "assert_ne!",
        ]
        .iter()
        .any(|m| a.ends_with(m))
    }

    fn fontes(pasta: &Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(pasta).expect("pasta do motor").flatten() {
            let p = e.path();
            let nome = p.file_stem().and_then(|n| n.to_str()).unwrap_or_default().to_string();
            let de_teste = nome.split('_').any(|t| matches!(t, "test" | "tests" | "testes")) || nome.ends_with("testes");
            if p.is_dir() && !de_teste {
                fontes(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") && !de_teste {
                out.push(p);
            }
        }
    }

    #[test]
    fn toda_mensagem_dos_motores_tem_traducao() {
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut arquivos = vec![];
        for c in ["fenkra-core", "fenkra-desenho", "fenkra-montagem", "fenkra-solidos"] {
            fontes(&raiz.join(c).join("src"), &mut arquivos);
        }
        let mut faltam = vec![];
        for p in arquivos {
            let s = std::fs::read_to_string(&p).expect("fonte").replace("\r\n", "\n");
            let (textos, code) = ler(&s);
            if code.windows(13).any(|w| w == b"#![cfg(test)]") {
                continue;
            }
            let blocos = blocos_de_teste(&code);
            for (ini, v) in textos {
                if blocos.iter().any(|(a, f)| (*a..*f).contains(&ini)) || !parece_mensagem(&v) {
                    continue;
                }
                let antes = String::from_utf8_lossy(&code[ini.saturating_sub(160)..ini]);
                if !fora_da_tela(&antes) && !tem_traducao(&v) && !tem_traducao(&modelo(&v)) {
                    faltam.push(format!("{}: {v:?}", p.file_name().unwrap_or_default().to_string_lossy()));
                }
            }
        }
        assert!(faltam.is_empty(), "{} mensagens sem tradução (ponha em textos_motor*.rs):\n{}", faltam.len(), faltam.join("\n"));
    }
}
