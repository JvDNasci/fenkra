// SPDX-License-Identifier: LGPL-2.1-or-later
//! `custos` (B118): o custo da peça aberta ou de uma montagem sem abrir o aplicativo, com a mesma
//! conta de [`fenkra_custos`]. O modelo de preços é um JSON da pasta; sem ele vale o de exemplo, e a
//! resposta diz isso. Pendente nunca vira zero: o total fica vazio até o que falta ser resolvido.

use crate::pasta::Pasta;
use crate::ErroApi;
use fenkra_core::Document;
use fenkra_custos::{campo_csv, csv_do_item, custear, Aviso, CustoItem, ModeloCusto, Pendencia, Valor};
use fenkra_montagem::bom::{bom, BomLevel};
use fenkra_montagem::custo::{custear_montagem, levantar, quantidades, CustoMontagem};
use fenkra_montagem::Assembly;
use serde_json::{json, Value};
use std::path::Path;

/// O que está sendo custeado.
pub(crate) enum Alvo<'a> {
    Peca(&'a Document),
    /// a montagem e a pasta de onde os caminhos dos componentes partem
    Montagem(&'a Assembly, &'a Path),
}

/// Grava `modelo_exemplo`, um modelo de custo para a pessoa preencher com os preços dela.
pub(crate) fn gravar_exemplo(pasta: &Pasta, arquivo: &str, sobrescrever: bool) -> Result<Value, ErroApi> {
    let texto = ModeloCusto::de_exemplo().para_json();
    pasta.gravar(arquivo, &["json"], sobrescrever, |f| std::fs::write(f, &texto).map_err(|e| ErroApi::novo("gravacao", e.to_string())))?;
    Ok(json!({ "modelo_exemplo": arquivo, "proximo": "troque os preços de exemplo pelos seus e repita com modelo" }))
}

fn modelo(pasta: &Pasta, args: &Value) -> Result<ModeloCusto, ErroApi> {
    match &args["modelo"] {
        Value::Null => Ok(ModeloCusto::de_exemplo()),
        Value::String(a) => {
            let t = pasta.ler_texto(a, &["json"])?;
            ModeloCusto::de_json(&t).map_err(|e| ErroApi::novo("modelo_de_custo", format!("'{a}': {e}; grave um de partida com modelo_exemplo")))
        }
        _ => Err(ErroApi::argumento("`modelo` é o nome de um arquivo .json da pasta")),
    }
}

/// Quantas unidades (peças ou conjuntos) o lote tem; a linha de comando manda como texto.
fn lote(args: &Value) -> Result<u32, ErroApi> {
    let n = match &args["quantidade"] {
        Value::Null => Some(1),
        Value::String(s) => s.trim().parse().ok(),
        v => v.as_u64(),
    };
    n.filter(|n| (1..=1_000_000).contains(n)).map(|n| n as u32).ok_or_else(|| ErroApi::argumento("`quantidade` é um número inteiro de 1 a 1000000"))
}

fn dinheiro(v: Option<Valor>) -> Value {
    v.map_or(Value::Null, |v| json!(v.texto('.')))
}

fn pendencia(p: &Pendencia) -> String {
    match p {
        Pendencia::SemMaterial => "peça sem material: defina o material".into(),
        Pendencia::SemPreco { material, perfil } if perfil.is_empty() => format!("sem preço para o material '{material}' no modelo de custo"),
        Pendencia::SemPreco { material, perfil } => format!("sem preço para o perfil '{perfil}' em '{material}' no modelo de custo"),
        Pendencia::SemMedida { material, base } => format!("'{material}' tem preço por {}, e a forma não tem essa medida: mude a base do preço", base.unidade()),
        Pendencia::SemProcesso(g) => format!("falta no modelo de custo um processo por {}", g.rotulo()),
        Pendencia::ProcessoSemTaxa(n) => format!("o processo '{n}' está sem hora ou sem tempo"),
        Pendencia::SemPrecoDeCompra(n) => format!("sem preço de compra para '{n}'"),
        Pendencia::SemQuantidade(m) if m.is_empty() => "a peça não tem sólido para medir".into(),
        Pendencia::SemQuantidade(m) => format!("corrija a peça antes: {m}"),
        Pendencia::ForaDoLimite => "número fora do limite: confira quantidades e preços".into(),
    }
}

fn aviso(a: &Aviso) -> String {
    match a {
        Aviso::SoMaterial => "nenhum processo entrou: o custo é só o do material".into(),
        Aviso::ProcessoDesligado(n) => format!("o processo '{n}' está desligado"),
    }
}

fn item(c: &CustoItem) -> Value {
    json!({
        "custo": dinheiro(c.custo()),
        "margem": dinheiro(c.margem()),
        "preco": dinheiro(c.preco()),
        "pendencias": c.pendencias.iter().map(pendencia).collect::<Vec<_>>(),
        "avisos": c.avisos.iter().map(aviso).collect::<Vec<_>>(),
    })
}

fn linhas(c: &CustoItem) -> Value {
    use fenkra_custos::Origem;
    json!(c.linhas.iter().map(|l| {
        let nome = match &l.origem {
            Origem::Material { material, perfil, .. } if perfil.is_empty() => material.clone(),
            Origem::Material { material, perfil, .. } => format!("{perfil} ({material})"),
            Origem::Processo { nome, .. } => nome.clone(),
            Origem::Compra(x) => x.item.clone(),
        };
        json!({ "item": nome, "quantidade": crate::r6(l.quantidade), "unidade": l.unidade, "taxa": l.taxa.texto('.'), "valor": l.valor.texto('.'), "exemplo": l.exemplo })
    }).collect::<Vec<_>>())
}

/// Lista da montagem em CSV; o total só fecha sem pendência.
fn csv_da_montagem(c: &CustoMontagem, m: &ModeloCusto) -> String {
    let v = |x: Option<Valor>| x.map_or_else(|| "pendente".to_string(), |x| x.texto(','));
    let mut t = String::from("peça;quantidade;custo;margem;preço\n");
    for p in &c.pecas {
        if p.custo.fora {
            t += &format!("{};{};fora;fora;fora\n", campo_csv(&p.peca.nome), p.custo.pecas);
        } else {
            t += &format!("{};{};{};{};{}\n", campo_csv(&p.peca.nome), p.custo.pecas, v(p.custo.custo()), v(p.custo.margem()), v(p.custo.preco()));
        }
    }
    let fecha = |x: Valor| v((c.pendentes() == 0).then_some(x));
    t += &format!("total;;{};{};{}\n", fecha(c.custo()), fecha(c.margem()), fecha(c.preco()));
    t += &format!("modelo de custo;{};;;\n", campo_csv(&format!("{} rev. {} ({})", m.nome, m.revisao, m.moeda.simbolo)));
    t
}

pub(crate) fn custos(pasta: &Pasta, alvo: Alvo, args: &Value) -> Result<Value, ErroApi> {
    let m = modelo(pasta, args)?;
    let n = lote(args)?;
    let (mut r, csv, exemplo) = match alvo {
        Alvo::Peca(doc) => {
            let c = custear(&quantidades(doc), n, &m);
            let mut r = item(&c);
            r["pecas"] = json!(n);
            r["linhas"] = linhas(&c);
            (r, csv_do_item(&c, &m, &|s| s.to_string()), c.usa_exemplo())
        }
        Alvo::Montagem(asm, dir) => {
            // nenhum componente é lido de fora da pasta, venha o .fka de onde vier
            for l in bom(asm, Some(dir), BomLevel::Pecas) {
                let relativo = l.path.strip_prefix(pasta.raiz()).unwrap_or(&l.path).to_string_lossy().replace('\\', "/");
                pasta.para_ler(&relativo, &["fkp"])?;
            }
            let pecas = levantar(asm, Some(dir), None).unwrap_or_default();
            if pecas.is_empty() {
                return Err(ErroApi::novo("sem_montagem", "a montagem não tem peças: use inserir_componente"));
            }
            let c = custear_montagem(&pecas, n, &m);
            let fecha = |v: Valor| dinheiro((c.pendentes() == 0).then_some(v));
            let lista: Vec<Value> = c
                .pecas
                .iter()
                .map(|p| {
                    let mut l = item(&p.custo);
                    l["peca"] = json!(p.peca.nome);
                    l["pecas"] = json!(p.custo.pecas);
                    l
                })
                .collect();
            let r = json!({ "conjuntos": n, "custo": fecha(c.custo()), "margem": fecha(c.margem()), "preco": fecha(c.preco()), "pendentes": c.pendentes(), "lista": lista });
            (r, csv_da_montagem(&c, &m), c.usa_exemplo())
        }
    };
    r["modelo"] = json!({ "nome": m.nome, "revisao": m.revisao, "moeda": m.moeda.simbolo, "usa_exemplo": exemplo });
    if let Some(a) = args["saida"].as_str() {
        let sobrescrever = args["sobrescrever"].as_bool().unwrap_or(false);
        pasta.gravar(a, &["csv"], sobrescrever, |f| std::fs::write(f, &csv).map_err(|e| ErroApi::novo("gravacao", e.to_string())))?;
        r["saida"] = json!(a);
    }
    Ok(r)
}
