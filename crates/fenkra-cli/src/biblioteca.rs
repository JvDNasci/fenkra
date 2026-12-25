// SPDX-License-Identifier: LGPL-2.1-or-later
//! Consulta à biblioteca de normas (B420): famílias de fixadores, tamanhos e a faixa de furo de
//! passagem de cada um. O agente que fura uma peça para um M6 lê o diâmetro aqui em vez de chutar.
//! Perfis estruturais (tubo, W, U, cantoneira...) saem do mesmo comando. Só lê a camada pública.

use crate::{r6, ErroApi};
use fenkra_conversor::arvore::nome_da_secao;
use fenkra_solidos::biblioteca::{familia, familias, Familia, Tamanho};
use fenkra_solidos::catalogo::{buscar, normalizar, Filtro};
use fenkra_solidos::structural::{self, Family};
use serde_json::{json, Value};

fn familia_resumo(f: &Familia) -> Value {
    json!({ "id": f.id, "nome": f.nome, "norma": f.norma, "tipo": f.tipo.rotulo(), "classe": f.classe, "tamanhos": f.tamanhos.len() })
}

fn tamanho_json(f: &Familia, t: &Tamanho) -> Value {
    let mut v = json!({ "designacao": t.designacao, "diametro_nominal": t.diametro_nominal().map(r6), "medidas": t.valores });
    if let Some((a, b)) = f.faixa_furo(t) {
        v["furo_passagem"] = json!({ "min": r6(a), "max": r6(b) });
    }
    if !t.comprimentos.is_empty() || !f.comprimentos.is_empty() {
        v["comprimentos"] = json!(if t.comprimentos.is_empty() { &f.comprimentos } else { &t.comprimentos });
    }
    v
}

/// Famílias de perfis estruturais: as de fábrica do comando e as do catálogo de normas.
pub(crate) fn perfis() -> Vec<Family> {
    let mut v = structural::builtin();
    for f in fenkra_solidos::perfis_catalogo::familias() {
        match v.iter_mut().find(|x| x.name == f.name && x.kind == f.kind) {
            Some(x) => f.sizes.into_iter().for_each(|t| {
                if !x.sizes.iter().any(|y| y.0 == t.0) {
                    x.sizes.push(t);
                }
            }),
            None => v.push(f),
        }
    }
    v
}

fn perfil_resumo(f: &Family) -> Value {
    json!({ "familia": f.name, "norma": f.norm, "secao": nome_da_secao(f.kind), "tamanhos": f.sizes.len() })
}

fn perfil_tamanho(f: &Family, t: &(String, Vec<f64>)) -> Value {
    json!({
        "designacao": t.0, "secao": nome_da_secao(f.kind),
        "cotas": t.1.iter().map(|x| r6(*x)).collect::<Vec<_>>(), "nomes_das_cotas": structural::dim_names(f.kind),
    })
}

/// Comparação sem acento, sem espaço e sem caixa: "40 X 3" acha "40x3".
fn chave(t: &str) -> String {
    normalizar(t).chars().filter(|c| !c.is_whitespace()).collect()
}

/// Cada palavra da busca casa com o nome da família, a norma, o tipo de seção ou uma designação.
fn achar_perfis(busca: &str) -> Vec<Value> {
    let palavras: Vec<String> = normalizar(busca).split_whitespace().map(str::to_string).collect();
    perfis()
        .iter()
        .filter_map(|f| {
            let texto = normalizar(&format!("perfil {} {} {}", f.name, f.norm, nome_da_secao(f.kind)));
            let mut tamanho = None;
            for p in &palavras {
                if let Some(t) = f.sizes.iter().find(|t| chave(&t.0) == chave(p)) {
                    tamanho = Some(t);
                } else if !texto.contains(p.as_str()) {
                    return None;
                }
            }
            let mut v = perfil_resumo(f);
            if let Some(t) = tamanho {
                v["tamanho"] = perfil_tamanho(f, t);
            }
            Some(v)
        })
        .collect()
}

/// Completa um `membro` pedido pelo catálogo: com `designacao` (e, se preciso, `familia`) e sem
/// `cotas`, entram a seção e as cotas da norma.
pub(crate) fn completar_membro(comando: &mut serde_json::Map<String, Value>) -> Result<(), ErroApi> {
    if let Some(cotas) = comando.get("cotas").and_then(Value::as_array).cloned() {
        // B627: sem designação a lista de corte saía com o perfil em branco
        if comando.get("designacao").and_then(Value::as_str).unwrap_or_default().is_empty() {
            // cota por parâmetro fica sem designação gravada: o cálculo a monta com o valor do momento
            let texto: Vec<String> = cotas.iter().map(|c| c.as_str().map(str::to_string).unwrap_or_else(|| c.to_string())).collect();
            if texto.iter().all(|t| t.parse::<f64>().is_ok()) {
                comando.insert("designacao".into(), json!(texto.join("x")));
            }
            if comando.get("familia").and_then(Value::as_str).unwrap_or_default().is_empty() {
                let secao = comando.get("secao").and_then(Value::as_str).unwrap_or_default().replace('_', " ");
                let mut letras = secao.chars();
                let nome = letras.next().map(|l| l.to_uppercase().collect::<String>() + letras.as_str()).unwrap_or_default();
                comando.insert("familia".into(), json!(nome));
            }
        }
        return Ok(());
    }
    let Some(d) = comando.get("designacao").and_then(Value::as_str).map(str::to_string) else { return Ok(()) };
    let familia = comando.get("familia").and_then(Value::as_str).map(chave);
    let secao = comando.get("secao").and_then(Value::as_str).map(str::to_string);
    let todos = perfis();
    let achados: Vec<(&Family, &(String, Vec<f64>))> = todos
        .iter()
        .filter(|f| familia.as_ref().is_none_or(|x| chave(&f.name) == *x) && secao.as_ref().is_none_or(|x| nome_da_secao(f.kind) == *x))
        .flat_map(|f| f.sizes.iter().filter(|t| chave(&t.0) == chave(&d)).map(move |t| (f, t)))
        .collect();
    match achados.as_slice() {
        [] => Err(ErroApi::novo("biblioteca", format!("perfil '{d}' não está no catálogo: procure com biblioteca busca=\"{d}\", ou passe `secao` e `cotas`"))),
        [(f, t), resto @ ..] => {
            if resto.iter().any(|(_, x)| x.1 != t.1) {
                let nomes: Vec<&str> = achados.iter().map(|(f, _)| f.name.as_str()).collect();
                return Err(ErroApi::novo("biblioteca", format!("'{d}' existe em mais de uma família com medidas diferentes: informe `familia` ({})", nomes.join("; "))));
            }
            comando.insert("secao".into(), json!(nome_da_secao(f.kind)));
            comando.insert("cotas".into(), json!(t.1.iter().map(|x| x.to_string()).collect::<Vec<_>>()));
            comando.insert("familia".into(), json!(f.name));
            comando.insert("designacao".into(), json!(t.0));
            Ok(())
        }
    }
}

/// `{}` lista as famílias de fixadores e de perfis; `busca` filtra por nome, norma, tipo e tamanho
/// ("M8", "sextavado M8", "40x3"); `familia` traz os tamanhos; `familia` + `tamanho` traz um só; `furo`
/// (mm) diz que tamanhos de fixador passam num furo desse diâmetro.
pub fn consultar(args: &Value) -> Result<Value, ErroApi> {
    let Some(id) = args["familia"].as_str() else {
        let busca = args["busca"].as_str().unwrap_or_default();
        let filtro = Filtro { busca: busca.to_string(), ..Default::default() };
        let mut lista: Vec<Value> = buscar(familias(), &filtro)
            .iter()
            .map(|a| {
                let mut v = familia_resumo(a.familia);
                if let Some(t) = &a.tamanho {
                    v["tamanho"] = json!(t);
                }
                v
            })
            .collect();
        // o nome longo não entra na busca do navegador; aqui vale quando nada mais casou
        if lista.is_empty() {
            let b = normalizar(busca);
            lista = familias().iter().filter(|f| normalizar(&f.nome).contains(&b)).map(familia_resumo).collect();
        }
        let perfis = achar_perfis(busca);
        let mut saida = json!({ "familias": lista, "perfis": perfis });
        if lista.is_empty() && saida["perfis"].as_array().is_some_and(Vec::is_empty) {
            saida["aviso"] = json!("nada encontrado: tente um tamanho (M8, 40x3), um tipo (sextavado, tubo) ou chame sem `busca` para ver tudo");
        }
        return Ok(saida);
    };
    if let Some(f) = perfis().iter().find(|f| chave(&f.name) == chave(id)) {
        let mut saida = perfil_resumo(f);
        match args["tamanho"].as_str() {
            Some(t) => {
                let tam = f.sizes.iter().find(|x| chave(&x.0) == chave(t)).ok_or_else(|| ErroApi::argumento(format!("a família '{}' não tem o tamanho '{t}'; chame sem `tamanho` para ver a lista", f.name)))?;
                saida["tamanho"] = perfil_tamanho(f, tam);
            }
            None => saida["lista"] = json!(f.sizes.iter().map(|t| perfil_tamanho(f, t)).collect::<Vec<_>>()),
        }
        return Ok(saida);
    }
    let f = familia(id).ok_or_else(|| ErroApi::novo("argumento", format!("família '{id}' não existe; consulte sem `familia` para ver a lista")))?;
    let mut saida = familia_resumo(f);
    if let Some(d) = args["furo"].as_f64() {
        saida["cabem_no_furo"] = json!(f.tamanhos_para_furo(d, 1e-6).iter().map(|t| t.designacao.clone()).collect::<Vec<_>>());
    }
    match args["tamanho"].as_str() {
        Some(t) => {
            let chave = Tamanho::chave_de(t);
            let tam = f.tamanhos.iter().find(|x| x.chave() == chave).ok_or_else(|| ErroApi::argumento(format!("a família '{id}' não tem o tamanho '{t}'")))?;
            saida["tamanho"] = tamanho_json(f, tam);
        }
        None => saida["lista"] = json!(f.tamanhos.iter().map(|t| tamanho_json(f, t)).collect::<Vec<_>>()),
    }
    Ok(saida)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn lista_familias_e_traz_furo_de_passagem_do_m6() {
        let r = consultar(&json!({})).unwrap();
        let l = r["familias"].as_array().unwrap();
        assert!(!l.is_empty(), "{r}");
        // primeira família que tem M6
        let id = familias().iter().find(|f| f.tamanhos.iter().any(|t| t.designacao == "M6")).map(|f| f.id.clone()).expect("biblioteca sem M6");
        let r = consultar(&json!({ "familia": id, "tamanho": "m 6" })).unwrap();
        let furo = &r["tamanho"]["furo_passagem"];
        let (a, b) = (furo["min"].as_f64().unwrap(), furo["max"].as_f64().unwrap());
        assert!(a > 6. && b > a && b < 8., "{r}");
        let r = consultar(&json!({ "familia": id, "furo": 6.6 })).unwrap();
        assert!(r["cabem_no_furo"].as_array().unwrap().iter().any(|t| t == "M6"), "{r}");
    }

    #[test]
    fn familia_inexistente_explica() {
        let e = consultar(&json!({ "familia": "nao-existe" })).unwrap_err();
        assert!(e.mensagem.contains("nao-existe"));
    }
}
