// SPDX-License-Identifier: LGPL-2.1-or-later
//! Recurso de usuário pela sessão (B496): guardar comandos num `.fku`, inserir em outra peça e refazer
//! quando a definição muda. As regras ficam em `fenkra_conversor::arvore`; aqui estão os arquivos, os
//! pedidos e a conferência do resultado.

use super::{arquivo_de, campos, texto, validar, Modelo, Sessao};
use crate::ErroApi;
use fenkra_conversor::arvore::{self, DefinicaoRecurso, PedidoEntrada, Peca, PublicadoRecurso};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const EXTENSAO: [&str; 1] = ["fku"];

fn falha(e: impl std::fmt::Display) -> ErroApi {
    ErroApi::novo("recurso", e.to_string())
}

fn mapa(args: &Value, chave: &str) -> Result<BTreeMap<String, Value>, ErroApi> {
    match &args[chave] {
        Value::Null => Ok(BTreeMap::new()),
        Value::Object(o) => Ok(o.iter().map(|(k, v)| (k.clone(), v.clone())).collect()),
        _ => Err(ErroApi::argumento(format!("`{chave}` é um objeto com o nome e o valor de cada um"))),
    }
}

fn valores(args: &Value) -> Result<BTreeMap<String, String>, ErroApi> {
    mapa(args, "valores")?
        .into_iter()
        .map(|(k, v)| match v {
            Value::Number(n) => Ok((k, n.to_string())),
            Value::String(s) => Ok((k, s)),
            _ => Err(ErroApi::argumento(format!("`valores.{k}` é um número ou uma expressão"))),
        })
        .collect()
}

fn pede(d: &DefinicaoRecurso) -> Value {
    let parametros: Vec<Value> = d
        .publicados
        .iter()
        .map(|p| json!({ "nome": p.nome, "descricao": p.descricao, "minimo": p.minimo, "maximo": p.maximo, "padrao": d.peca.parametros.iter().find(|x| x.nome == p.nome).map(|x| x.expressao.clone()) }))
        .collect();
    json!({
        "nome": d.nome,
        "descricao": d.descricao,
        "entradas": d.entradas.iter().map(|e| json!({ "nome": e.nome, "tipo": e.tipo, "descricao": e.descricao })).collect::<Vec<_>>(),
        "parametros": parametros,
    })
}

impl Sessao {
    fn ler_recurso(&self, arquivo: &str) -> Result<DefinicaoRecurso, ErroApi> {
        DefinicaoRecurso::ler(&self.pasta.ler_texto(arquivo, &EXTENSAO)?).map_err(|e| falha(format!("'{arquivo}': {e}")))
    }

    pub(super) fn salvar_recurso(&mut self, args: &Value) -> Result<Value, ErroApi> {
        campos(args, &["arquivo", "itens", "nome", "descricao", "entradas", "publicados", "sobrescrever"])?;
        let arquivo = texto(args, "arquivo")?;
        let itens: Vec<String> = serde_json::from_value(args["itens"].clone()).map_err(|_| ErroApi::argumento("`itens` é a lista dos ids que entram no recurso"))?;
        let entradas: Vec<PedidoEntrada> = match &args["entradas"] {
            Value::Null => vec![],
            v => serde_json::from_value(v.clone()).map_err(|e| ErroApi::argumento(format!("`entradas`: {e}; cada uma é {{nome, onde: [\"item.campo\"]}}")))?,
        };
        let publicados = match &args["publicados"] {
            Value::Null => vec![],
            Value::Array(l) => l
                .iter()
                .map(|p| match p {
                    Value::String(n) => Ok(PublicadoRecurso { nome: n.clone(), descricao: String::new(), minimo: None, maximo: None }),
                    v => serde_json::from_value(v.clone()).map_err(|e| ErroApi::argumento(format!("`publicados`: {e}"))),
                })
                .collect::<Result<Vec<_>, _>>()?,
            _ => return Err(ErroApi::argumento("`publicados` é a lista dos parâmetros que quem insere pode mudar")),
        };
        let nome = args["nome"].as_str().unwrap_or("Recurso de usuário");
        let d = DefinicaoRecurso::de_peca(self.peca()?, nome, args["descricao"].as_str().unwrap_or_default(), &itens, &entradas, publicados).map_err(falha)?;
        let conteudo = serde_json::to_string_pretty(&d).map_err(falha)?;
        self.pasta.gravar(&arquivo, &EXTENSAO, args["sobrescrever"].as_bool().unwrap_or(false), |p| std::fs::write(p, &conteudo).map_err(|e| ErroApi::novo("gravacao", e.to_string())))?;
        let mut v = pede(&d);
        v["arquivo"] = json!(arquivo);
        Ok(v)
    }

    pub(super) fn recursos(&self, args: &Value) -> Result<Value, ErroApi> {
        campos(args, &["arquivo"])?;
        if let Some(a) = args["arquivo"].as_str() {
            return Ok(pede(&self.ler_recurso(a)?));
        }
        let lista: Vec<Value> = self
            .peca()?
            .recursos
            .iter()
            .map(|r| {
                let mut v = json!({ "id": r.id, "recurso": r.recurso, "itens": r.itens, "parametros": r.parametros, "entradas": r.entradas });
                match self.ler_recurso(&r.recurso) {
                    Ok(d) => v["desatualizado"] = json!(d.impressao() != r.definicao),
                    Err(e) => v["sem_definicao"] = json!(e.mensagem),
                }
                v
            })
            .collect();
        Ok(json!({ "recursos": lista }))
    }

    /// Troca a peça só se ela lê, se os limites do recurso valem e se nenhum item que calculava antes
    /// passou a dar erro.
    fn aplicar_recurso(&mut self, nova: &Peca, usados: &[(String, DefinicaoRecurso)]) -> Result<Value, ErroApi> {
        let v = serde_json::to_value(arquivo_de(nova)).map_err(falha)?;
        let nova = validar(&v).map_err(|e| falha(e.mensagem))?;
        let lida = arvore::ler_peca_com(&nova, &mut self.cache).map_err(falha)?;
        let vars = lida.doc.eval_params().map_err(falha)?;
        for (id, d) in usados {
            d.conferir_limites(id, &vars).map_err(falha)?;
        }
        let antes = self.itens_com_erro()?;
        self.trocar(Modelo::Arvore(nova));
        let depois = self.itens_com_erro()?;
        if let Some((nome, m)) = depois.into_iter().find(|(n, _)| !antes.iter().any(|(a, _)| a == n)) {
            self.desfazer()?;
            return Err(falha(format!("com esse pedido o item '{nome}' dá erro: {m}")));
        }
        let r = self.recalcular()?;
        Ok(json!({ "status": r["status"], "volume": r["volume"], "caixa": r["caixa"] }))
    }

    fn itens_com_erro(&mut self) -> Result<Vec<(String, String)>, ErroApi> {
        let c = self.calcular()?;
        Ok(c.doc.features.iter().filter_map(|f| if let Some(fenkra_solidos::Status::Error(m)) = c.r.status.get(&f.id) { Some((f.name.clone(), m.to_string())) } else { None }).collect())
    }

    pub(super) fn inserir_recurso(&mut self, args: &Value) -> Result<Value, ErroApi> {
        campos(args, &["arquivo", "id", "entradas", "valores"])?;
        let arquivo = texto(args, "arquivo")?;
        let d = self.ler_recurso(&arquivo)?;
        let peca = self.peca()?;
        let id = match &args["id"] {
            Value::Null => (1..).map(|n| format!("r{n}")).find(|id| !peca.recursos.iter().any(|r| r.id == *id)).unwrap_or_default(),
            _ => texto(args, "id")?,
        };
        let nova = d.inserir(peca, &id, &arquivo, &mapa(args, "entradas")?, &valores(args)?).map_err(falha)?;
        let posto = nova.recursos.last().cloned();
        let mut v = self.aplicar_recurso(&nova, &[(id.clone(), d)])?;
        v["id"] = json!(id);
        if let Some(r) = posto {
            v["itens"] = json!(r.itens);
            v["referencias"] = json!(r.referencias);
            v["parametros"] = json!(r.parametros);
        }
        Ok(v)
    }

    pub(super) fn atualizar_recurso(&mut self, args: &Value) -> Result<Value, ErroApi> {
        campos(args, &["id", "entradas", "valores"])?;
        let (entradas, valores) = (mapa(args, "entradas")?, valores(args)?);
        let mut nova = self.peca()?.clone();
        let ids: Vec<(String, String)> = match args["id"].as_str() {
            Some(id) => nova.recursos.iter().filter(|r| r.id == id).map(|r| (r.id.clone(), r.recurso.clone())).collect(),
            None if !entradas.is_empty() || !valores.is_empty() => return Err(ErroApi::argumento("`entradas` e `valores` valem para um recurso: diga qual em `id`")),
            None => nova.recursos.iter().map(|r| (r.id.clone(), r.recurso.clone())).collect(),
        };
        if ids.is_empty() {
            return Err(falha(match args["id"].as_str() {
                Some(id) => format!("a peça não tem o recurso '{id}'"),
                None => "a peça não tem recurso de usuário com vínculo; um .fkp não guarda o vínculo, abra o .fkx".to_string(),
            }));
        }
        let mut usados = vec![];
        for (id, arquivo) in &ids {
            let d = self.ler_recurso(arquivo)?;
            nova = d.atualizar(&nova, id, &entradas, &valores).map_err(falha)?;
            usados.push((id.clone(), d));
        }
        let mut v = self.aplicar_recurso(&nova, &usados)?;
        v["atualizados"] = json!(ids.into_iter().map(|(id, _)| id).collect::<Vec<_>>());
        Ok(v)
    }
}
