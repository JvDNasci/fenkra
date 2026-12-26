// SPDX-License-Identifier: LGPL-2.1-or-later
//! Roteiro (B131, ADR 0145): os comandos da sessão em JSON, com parâmetros, repetição e condição.
//!
//! É dado, não código: `${expressão}` usa a mesma conta dos parâmetros da peça, e o que toca em arquivo
//! são só os comandos, pela [`crate::pasta::Pasta`]. Os limites garantem que todo roteiro termina. Se um
//! passo falha, a sessão volta ao que era antes.

use super::{campos, Sessao, COMANDOS_DE_MODELO};
use crate::{r6, ErroApi};
use fenkra_core::expr;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

pub(crate) const FORMATO: &str = "fenkra-roteiro";
const VERSAO: u64 = 1;
const MAX_COMANDOS: usize = 2000;
/// voltas de laço, para um laço sem comando dentro também acabar
const MAX_VOLTAS: usize = 20_000;
const MAX_NIVEIS: usize = 8;
const MAX_TEXTO: usize = 1 << 20;

type Vars = HashMap<String, f64>;

/// O que um passo pode chamar: o que muda o modelo, mais gravar. `desfazer` e a leitura de outro
/// registro ficam fora, porque mexem no histórico que o roteiro usa para voltar atrás.
fn permitido(comando: &str) -> bool {
    matches!(comando, "salvar" | "salvar_montagem" | "salvar_recurso") || (comando != "desfazer" && COMANDOS_DE_MODELO.contains(&comando))
}

fn falha(onde: &str, motivo: impl std::fmt::Display) -> ErroApi {
    ErroApi::novo("roteiro", if onde.is_empty() { motivo.to_string() } else { format!("{onde}: {motivo}") })
}

/// Expressão ou número, no lugar em que se espera uma conta.
fn conta(v: &Value, vars: &Vars, onde: &str) -> Result<f64, ErroApi> {
    let r = match v {
        Value::Number(n) => return n.as_f64().ok_or_else(|| falha(onde, "número inválido")),
        Value::String(s) => expr::eval_str(s, vars).map_err(|e| falha(onde, format!("'{s}': {e}")))?,
        _ => return Err(falha(onde, "aqui vai um número ou uma expressão")),
    };
    if r.is_finite() {
        Ok(r)
    } else {
        Err(falha(onde, "a conta não tem valor finito"))
    }
}

/// Condição: uma conta (zero é falso) ou `{a, op, b}`.
fn condicao(v: &Value, vars: &Vars, onde: &str) -> Result<bool, ErroApi> {
    let Value::Object(o) = v else { return Ok(conta(v, vars, onde)? != 0.) };
    if let Some(k) = o.keys().find(|k| !["a", "op", "b"].contains(&k.as_str())) {
        return Err(falha(onde, format!("campo '{k}' não existe na condição; use a, op, b")));
    }
    let (a, b) = (conta(&v["a"], vars, onde)?, conta(&v["b"], vars, onde)?);
    // conta decimal: 0,1 + 0,2 tem de ser igual a 0,3
    let igual = (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.);
    Ok(match v["op"].as_str() {
        Some("<") => a < b && !igual,
        Some("<=") => a < b || igual,
        Some(">") => a > b && !igual,
        Some(">=") => a > b || igual,
        Some("==") => igual,
        Some("!=") => !igual,
        _ => return Err(falha(onde, "`op` é <, <=, >, >=, == ou !=")),
    })
}

fn numero(x: f64) -> Value {
    // inteiro sai como inteiro: serve de id, quantidade e nome de arquivo
    if x.fract() == 0. && x.abs() < 1e15 {
        json!(x as i64)
    } else {
        json!(x)
    }
}

/// Troca `${conta}` num texto. O texto que é só uma conta vira número.
fn texto(s: &str, vars: &Vars, onde: &str) -> Result<Value, ErroApi> {
    if !s.contains("${") {
        return Ok(json!(s));
    }
    let mut fora = String::new();
    let mut resto = s;
    while let Some(i) = resto.find("${") {
        let fim = resto[i..].find('}').map(|f| i + f).ok_or_else(|| falha(onde, format!("'{s}': falta fechar `${{`")))?;
        let v = numero(conta(&json!(resto[i + 2..fim]), vars, onde)?);
        if i == 0 && fim + 1 == s.len() {
            return Ok(v);
        }
        fora.push_str(&resto[..i]);
        fora.push_str(&v.to_string());
        resto = &resto[fim + 1..];
    }
    fora.push_str(resto);
    Ok(json!(fora))
}

fn trocar(v: &Value, vars: &Vars, onde: &str) -> Result<Value, ErroApi> {
    Ok(match v {
        Value::String(s) => texto(s, vars, onde)?,
        Value::Array(l) => Value::Array(l.iter().map(|x| trocar(x, vars, onde)).collect::<Result<_, _>>()?),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| Ok((k.clone(), trocar(x, vars, onde)?))).collect::<Result<Map<_, _>, ErroApi>>()?),
        _ => v.clone(),
    })
}

fn nome_de_variavel(n: &str, onde: &str) -> Result<(), ErroApi> {
    let bom = n.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !bom || expr::is_constant(n) {
        return Err(falha(onde, format!("'{n}' não serve de nome: comece com letra, sem acento nem espaço, e não use nome de constante")));
    }
    Ok(())
}

struct Expansao {
    vars: Vars,
    comandos: Vec<(String, Value)>,
    voltas: usize,
}

impl Expansao {
    fn passos(&mut self, v: &Value, onde: &str, nivel: usize) -> Result<(), ErroApi> {
        let lista = v.as_array().ok_or_else(|| falha(onde, "aqui vai uma lista de passos"))?;
        if nivel > MAX_NIVEIS {
            return Err(falha(onde, format!("o roteiro aceita até {MAX_NIVEIS} níveis de repetição e condição")));
        }
        for (i, p) in lista.iter().enumerate() {
            self.passo(p, &format!("{onde}[{i}]"), nivel)?;
        }
        Ok(())
    }

    fn definir(&mut self, v: &Value, onde: &str) -> Result<(), ErroApi> {
        let o = v.as_object().ok_or_else(|| falha(onde, "aqui vai um objeto {nome: expressão}"))?;
        // JSON não garante a ordem dos campos: todas as contas usam os valores de antes
        let mut novos = vec![];
        for (n, e) in o {
            nome_de_variavel(n, onde)?;
            novos.push((n.clone(), conta(e, &self.vars, &format!("{onde}.{n}"))?));
        }
        self.vars.extend(novos);
        Ok(())
    }

    fn passo(&mut self, p: &Value, onde: &str, nivel: usize) -> Result<(), ErroApi> {
        let o = p.as_object().ok_or_else(|| falha(onde, "cada passo é um objeto"))?;
        let so = |aceitos: &[&str]| match o.keys().find(|k| !aceitos.contains(&k.as_str())) {
            Some(k) => Err(falha(onde, format!("campo '{k}' não existe neste passo; aceitos: {}", aceitos.join(", ")))),
            None => Ok(()),
        };
        if let Some(c) = o.get("comando") {
            so(&["comando", "args", "nota"])?;
            let c = c.as_str().ok_or_else(|| falha(onde, "`comando` é um texto"))?;
            if !permitido(c) {
                return Err(falha(onde, format!("'{c}' não pode entrar em roteiro: só comandos que mudam o modelo, salvar, salvar_montagem e salvar_recurso")));
            }
            if self.comandos.len() == MAX_COMANDOS {
                return Err(falha(onde, format!("o roteiro passa de {MAX_COMANDOS} comandos")));
            }
            let args = match o.get("args") {
                None => json!({}),
                Some(a) if a.is_object() => trocar(a, &self.vars, onde)?,
                Some(_) => return Err(falha(onde, "`args` é um objeto")),
            };
            self.comandos.push((c.to_string(), args));
        } else if let Some(n) = o.get("repetir") {
            so(&["repetir", "indice", "passos", "nota"])?;
            let n = conta(n, &self.vars, onde)?;
            if n < 0. || n.fract().abs() > 1e-9 || n > MAX_VOLTAS as f64 {
                return Err(falha(onde, format!("`repetir` pede um número inteiro de 0 a {MAX_VOLTAS}, e a conta deu {n}")));
            }
            let indice = o.get("indice").map_or(Some("i"), Value::as_str).ok_or_else(|| falha(onde, "`indice` é o nome da variável que conta de 0 em diante"))?;
            nome_de_variavel(indice, onde)?;
            let passos = o.get("passos").ok_or_else(|| falha(onde, "falta `passos`"))?;
            let antes = self.vars.get(indice).copied();
            for k in 0..n.round() as usize {
                self.voltas += 1;
                if self.voltas > MAX_VOLTAS {
                    return Err(falha(onde, format!("o roteiro passa de {MAX_VOLTAS} repetições")));
                }
                self.vars.insert(indice.to_string(), k as f64);
                self.passos(passos, &format!("{onde}.passos"), nivel + 1)?;
            }
            match antes {
                Some(v) => self.vars.insert(indice.to_string(), v),
                None => self.vars.remove(indice),
            };
        } else if let Some(c) = o.get("se") {
            so(&["se", "entao", "senao", "nota"])?;
            let ramo = if condicao(c, &self.vars, onde)? { "entao" } else { "senao" };
            if o.get("entao").is_none() {
                return Err(falha(onde, "falta `entao`"));
            }
            if let Some(p) = o.get(ramo) {
                self.passos(p, &format!("{onde}.{ramo}"), nivel + 1)?;
            }
        } else if let Some(d) = o.get("definir") {
            so(&["definir", "nota"])?;
            self.definir(d, onde)?;
        } else {
            return Err(falha(onde, "o passo precisa de `comando`, `repetir`, `se` ou `definir`"));
        }
        Ok(())
    }
}

/// Confere o roteiro e devolve a lista plana de comandos, sem rodar nada.
pub(crate) fn expandir(roteiro: &Value, valores: &Value) -> Result<(Vec<(String, Value)>, Vars), ErroApi> {
    let o = roteiro.as_object().ok_or_else(|| falha("", "o roteiro é um objeto JSON"))?;
    if let Some(k) = o.keys().find(|k| !["formato", "format_version", "nome", "descricao", "parametros", "passos"].contains(&k.as_str())) {
        return Err(falha("", format!("campo '{k}' não existe no roteiro")));
    }
    if roteiro["formato"] != FORMATO {
        return Err(falha("", format!("`formato` tem de ser \"{FORMATO}\"")));
    }
    match roteiro["format_version"].as_u64() {
        Some(VERSAO) => {}
        Some(n) if n > VERSAO => return Err(falha("", format!("o roteiro é da versão {n}, de um Fenkra mais novo"))),
        _ => return Err(falha("", "`format_version` falta ou não vale")),
    }
    let mut e = Expansao { vars: Vars::new(), comandos: vec![], voltas: 0 };
    let padrao = match &roteiro["parametros"] {
        Value::Null => Map::new(),
        Value::Object(p) => p.clone(),
        _ => return Err(falha("parametros", "aqui vai um objeto {nome: valor}")),
    };
    // um valor padrão é número: a conta entre parâmetros fica num `definir`, que tem ordem
    for (n, v) in &padrao {
        nome_de_variavel(n, "parametros")?;
        let x = conta(v, &Vars::new(), &format!("parametros.{n}"))?;
        e.vars.insert(n.clone(), x);
    }
    match valores {
        Value::Null => {}
        Value::Object(p) => {
            for (n, v) in p {
                if !padrao.contains_key(n) {
                    return Err(falha("valores", format!("o roteiro não tem o parâmetro '{n}'; tem: {}", padrao.keys().cloned().collect::<Vec<_>>().join(", "))));
                }
                let x = conta(v, &Vars::new(), &format!("valores.{n}"))?;
                e.vars.insert(n.clone(), x);
            }
        }
        _ => return Err(falha("valores", "aqui vai um objeto {nome: valor}")),
    }
    let parametros = e.vars.clone();
    e.passos(&roteiro["passos"], "passos", 0)?;
    if e.comandos.is_empty() {
        return Err(falha("", "com esses valores o roteiro não chama nenhum comando"));
    }
    Ok((e.comandos, parametros))
}

/// Lê o texto de um roteiro, com teto de tamanho.
pub(crate) fn ler(texto: &str) -> Result<Value, ErroApi> {
    if texto.len() > MAX_TEXTO {
        return Err(falha("", "o roteiro passa de 1 MB"));
    }
    serde_json::from_str(texto).map_err(|e| falha("", format!("não é JSON: {e}")))
}

/// Arquivos que um comando já feito deixou no disco: eles não voltam com a sessão.
fn arquivos_gravados(comando: &str, args: &Value, saida: &Value) -> Vec<String> {
    match comando {
        "vincular" => args["para"].as_str().map(str::to_string).into_iter().collect(),
        "atualizar_vinculos" => saida["pecas_regravadas"].as_array().into_iter().flatten().filter_map(|a| a.as_str().map(str::to_string)).collect(),
        "inserir_da_biblioteca" => saida["arquivo"].as_str().map(str::to_string).into_iter().collect(),
        c if c.starts_with("salvar") => args["arquivo"].as_str().map(str::to_string).into_iter().collect(),
        _ => vec![],
    }
}

impl Sessao {
    /// Roda um roteiro da pasta (`arquivo`) ou escrito no pedido (`roteiro`). `simular` só mostra os
    /// comandos que sairiam.
    pub(super) fn roteiro(&mut self, args: &Value) -> Result<Value, ErroApi> {
        campos(args, &["arquivo", "roteiro", "valores", "simular"])?;
        let r = match (args["arquivo"].as_str(), &args["roteiro"]) {
            (Some(a), Value::Null) => ler(&self.pasta.ler_texto(a, &["json"])?)?,
            (None, r @ Value::Object(_)) => r.clone(),
            _ => return Err(ErroApi::argumento("diga o `arquivo` .json do roteiro ou escreva o `roteiro`, um dos dois")),
        };
        let (comandos, parametros) = expandir(&r, &args["valores"])?;
        let parametros: Map<String, Value> = parametros.into_iter().map(|(n, v)| (n, json!(r6(v)))).collect();
        if args["simular"].as_bool().unwrap_or(false) {
            let lista: Vec<Value> = comandos.iter().map(|(c, a)| json!({ "comando": c, "args": a })).collect();
            return Ok(json!({ "simulado": true, "parametros": parametros, "total": lista.len(), "comandos": lista }));
        }

        let antes = (self.modelo.clone(), self.montagem.clone());
        let passos_antes = self.historico.len();
        let geradores = self.geradores.clone();
        // só o que deu certo inteiro entra no registro, senão refazer a sessão traria um pedaço
        let registrar = std::mem::replace(&mut self.registrar, false);
        let mut gravados: Vec<String> = vec![];
        let mut ultimo = Value::Null;
        let mut erro = None;
        for (i, (c, a)) in comandos.iter().enumerate() {
            let e = match self.executar(c, a) {
                // o item entrou na árvore, mas não calcula: aqui não há quem olhe o status
                Ok(v) if v["status"] == "erro" => v["mensagem"].as_str().unwrap_or("o item não calcula").to_string(),
                Ok(v) => {
                    gravados.extend(arquivos_gravados(c, a, &v));
                    ultimo = v;
                    continue;
                }
                Err(e) => e.to_string(),
            };
            erro = Some(format!("o comando {} de {} ({c}) falhou: {e}", i + 1, comandos.len()));
            break;
        }
        self.registrar = registrar;
        if let Some(m) = erro {
            (self.modelo, self.montagem) = antes;
            self.historico.truncate(passos_antes);
            self.geradores = geradores;
            self.calculado = None;
            let ficou = if gravados.is_empty() { String::new() } else { format!(". Estes arquivos já tinham sido gravados e ficaram: {}", gravados.join(", ")) };
            return Err(falha("", format!("{m}. A peça e a montagem voltaram ao que eram{ficou}")));
        }
        // o roteiro inteiro é um passo só para desfazer
        if self.historico.len() > passos_antes {
            self.historico.truncate(passos_antes);
            self.historico.push(antes);
        }
        for (c, a) in comandos.iter().filter(|(c, _)| COMANDOS_DE_MODELO.contains(&c.as_str())) {
            self.anotar(c, a)?;
        }
        Ok(json!({ "comandos": comandos.len(), "parametros": parametros, "gravados": gravados, "ultimo": ultimo }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base(passos: Value) -> Value {
        json!({ "formato": FORMATO, "format_version": 1, "parametros": { "n": 3, "passo": 12.5 }, "passos": passos })
    }

    #[test]
    fn repeticao_condicao_e_conta_dao_a_lista_certa() {
        let r = base(json!([
            { "definir": { "fim": "(n - 1) * passo" } },
            { "repetir": "n", "indice": "k", "passos": [
                { "se": { "a": "k * passo", "op": "<", "b": "fim" }, "entao": [{ "comando": "definir_parametro", "args": { "nome": "x${k}", "expressao": "${k * passo}" } }], "senao": [{ "comando": "nova_peca", "args": { "nome": "fim em ${fim} mm" } }] },
            ] },
        ]));
        let (c, _) = expandir(&r, &Value::Null).unwrap();
        // k = 0 → 0; k = 1 → 12,5; k = 2 → 25, que é o fim
        assert_eq!(c[0], ("definir_parametro".to_string(), json!({ "nome": "x0", "expressao": 0 })));
        assert_eq!(c[1].1, json!({ "nome": "x1", "expressao": 12.5 }));
        assert_eq!(c[2], ("nova_peca".to_string(), json!({ "nome": "fim em 25 mm" })));
        assert_eq!(expandir(&r, &json!({ "n": 5 })).unwrap().0.len(), 5);
    }

    #[test]
    fn roteiro_errado_diz_onde_e_nenhum_fica_sem_fim() {
        let erro = |p: Value| expandir(&base(p), &Value::Null).unwrap_err().mensagem;
        assert!(erro(json!([{ "comando": "exportar" }])).starts_with("passos[0]"));
        for c in ["desfazer", "reproduzir", "roteiro", "servir"] {
            assert!(erro(json!([{ "comando": c }])).contains("não pode entrar"));
        }
        assert!(erro(json!([{ "comando": "nova_peca", "arg": {} }])).contains("arg"));
        assert!(erro(json!([{ "comando": "nova_peca", "args": { "nome": "${zz}" } }])).contains("zz"));
        assert!(erro(json!([{ "comando": "nova_peca", "args": { "nome": "${n" } }])).contains("fechar"));
        assert!(erro(json!([{ "repetir": 2.5, "passos": [] }])).contains("inteiro"));
        assert!(erro(json!([{ "repetir": 5000, "passos": [{ "comando": "nova_peca" }] }])).contains("2000"));
        assert!(erro(json!([{ "repetir": 20000, "passos": [{ "repetir": 20000, "passos": [] }] }])).contains("repetições"));
        assert!(erro(json!([])).contains("nenhum comando"));
        let mut fundo = json!([{ "comando": "nova_peca" }]);
        for _ in 0..9 {
            fundo = json!([{ "se": 1, "entao": fundo }]);
        }
        assert!(erro(fundo).contains("níveis"));
        assert!(expandir(&base(json!([{ "comando": "nova_peca" }])), &json!({ "m": 1 })).unwrap_err().mensagem.contains("'m'"));
    }
}
