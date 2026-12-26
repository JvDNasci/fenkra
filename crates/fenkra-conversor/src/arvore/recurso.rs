// SPDX-License-Identifier: LGPL-2.1-or-later
//! Recurso de usuário (B496, ADR 0145): alguns comandos de uma peça guardados num arquivo `.fku`, com as
//! entradas que mudam de peça para peça (plano, arestas, posição) e os parâmetros publicados.
//!
//! Inserir copia os comandos para a árvore da peça com ids e parâmetros próprios da inserção. Nada fica
//! escondido: depois de inserido, cada item é um item comum. A peça guarda em `recursos` de onde ele
//! veio, e [`DefinicaoRecurso::atualizar`] refaz a cópia quando a definição muda.

use super::esquema::{cada_texto, conferir_parte, Texto};
use super::*;
use crate::ErroConv;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};

pub const FORMATO_RECURSO: &str = "fenkra-recurso";
pub const VERSAO_RECURSO: u32 = 1;

/// O que uma entrada pede a quem insere.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoEntrada {
    /// "XY", "XZ", "YZ" ou {referencia}
    Plano,
    /// "X", "Y", "Z", {referencia}, {esboco, curva}, {origem, direcao}...
    Eixo,
    /// id de um esboço da peça
    Esboco,
    /// curva de esboço, referência ou {pontos}
    Caminho,
    /// pontos [x, y, z] sobre as arestas, "todas" ou {geradas_por}
    Arestas,
    /// ponto [x, y, z] sobre a aresta
    Aresta,
    /// pontos [x, y, z] sobre as faces
    Faces,
    /// [u, v]: onde fica a origem do esboço no plano dele
    Posicao,
}

impl TipoEntrada {
    /// O campo diz o que a entrada é: o formato usa sempre o mesmo nome para a mesma coisa.
    fn do_campo(campo: &str) -> Option<TipoEntrada> {
        Some(match campo {
            "plano" | "base" | "sistema" => TipoEntrada::Plano,
            "eixo" | "direcao" | "direcao2" => TipoEntrada::Eixo,
            "esboco" => TipoEntrada::Esboco,
            "caminho" => TipoEntrada::Caminho,
            "arestas" => TipoEntrada::Arestas,
            "aresta" => TipoEntrada::Aresta,
            "faces" => TipoEntrada::Faces,
            "posicao" => TipoEntrada::Posicao,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entrada {
    pub nome: String,
    pub tipo: TipoEntrada,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub descricao: String,
    /// ponteiros JSON dentro de `peca`: a mesma entrada pode servir a vários comandos
    pub onde: Vec<String>,
}

/// Parâmetro que quem insere pode mudar. O padrão é a expressão dele em `peca.parametros`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicadoRecurso {
    pub nome: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub descricao: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minimo: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maximo: Option<f64>,
}

/// Entrada pedida ao guardar: `onde` é `item.campo` ou `item.campo.campo`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PedidoEntrada {
    pub nome: String,
    #[serde(default)]
    pub descricao: String,
    pub onde: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefinicaoRecurso {
    pub formato: String,
    pub format_version: u32,
    pub nome: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub descricao: String,
    #[serde(default)]
    pub entradas: Vec<Entrada>,
    #[serde(default)]
    pub publicados: Vec<PublicadoRecurso>,
    /// só os itens, as referências e os parâmetros do recurso
    pub peca: Peca,
}

type Res<T> = Result<T, ErroConv>;

fn erro(motivo: impl Into<String>) -> ErroConv {
    ErroConv::Leitura(motivo.into())
}

/// Nome que serve de prefixo de parâmetro.
fn identificador(n: &str) -> bool {
    n.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Id de ponto ou curva de um esboço: vale só dentro dele e não é renomeado.
fn local(caminho: &str) -> bool {
    ["/comando/pontos/", "/comando/curvas/", "/comando/tangentes/", "/comando/restricoes/"].iter().any(|p| caminho.contains(p)) || matches!(caminho.rsplit('/').next(), Some("curva" | "ponto"))
}

/// Troca os nomes de uma vez: um depois do outro, `a → r1_a` pegaria um parâmetro que já se chamava `r1_a`.
fn trocar_nomes(src: &str, nomes: &HashMap<String, String>) -> String {
    let mut fora = String::with_capacity(src.len());
    let mut palavra = String::new();
    for c in src.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '.' {
            palavra.push(c);
            continue;
        }
        fora.push_str(nomes.get(&palavra).unwrap_or(&palavra));
        palavra.clear();
        fora.push(c);
    }
    fora.push_str(nomes.get(&palavra).unwrap_or(&palavra));
    fora
}

/// Parâmetros que uma expressão usa. Expressão vazia ou com erro não usa nenhum: a leitura da peça acusa.
fn usados(expr: &str) -> Vec<String> {
    let mut v = vec![];
    if let Ok(a) = fenkra_core::expr::parse(expr) {
        fenkra_core::expr::names(&a, &mut v);
    }
    v.retain(|n| !fenkra_core::expr::is_constant(n));
    v
}

fn em_json(p: &Peca) -> Res<Value> {
    serde_json::to_value(p).map_err(|e| erro(e.to_string()))
}

fn conferir_peca(v: &Value) -> Res<()> {
    conferir_parte("peca", v).map_err(|e| erro(e.to_string()))
}

/// Ponteiro de `item.campo` em `peca`, e o campo final.
fn ponteiro(peca: &Peca, onde: &str) -> Res<(String, TipoEntrada)> {
    let (id, campo) = onde.split_once('.').ok_or_else(|| erro(format!("entrada em '{onde}': use item.campo, por exemplo esboco1.plano")))?;
    let base = if let Some(i) = peca.arvore.iter().position(|i| i.id == id) {
        format!("/arvore/{i}/comando")
    } else if let Some(i) = peca.referencias.iter().position(|r| r.id == id) {
        format!("/referencias/{i}/definicao")
    } else {
        return Err(erro(format!("entrada em '{onde}': '{id}' não está entre os itens do recurso")));
    };
    let ultimo = campo.rsplit('.').next().unwrap_or_default();
    let tipo = TipoEntrada::do_campo(ultimo).ok_or_else(|| erro(format!("entrada em '{onde}': '{ultimo}' não pode ser entrada; podem plano, base, eixo, direcao, esboco, caminho, arestas, aresta, faces e posicao de esboço. Para medida, publique o parâmetro")))?;
    Ok((format!("{base}/{}", campo.replace('.', "/")), tipo))
}

/// A posição só existe em esboço, e pode faltar no arquivo (é a origem do plano).
fn conferir_ponteiro(v: &Value, p: &str, tipo: TipoEntrada) -> bool {
    let dentro = (p.starts_with("/arvore/") && p.contains("/comando/")) || (p.starts_with("/referencias/") && p.contains("/definicao/"));
    let certo = TipoEntrada::do_campo(p.rsplit('/').next().unwrap_or_default()) == Some(tipo);
    let existe = match p.strip_suffix("/posicao") {
        Some(cmd) if tipo == TipoEntrada::Posicao => v.pointer(cmd).is_some_and(|c| c["tipo"] == "esboco"),
        _ => v.pointer(p).is_some_and(|x| !x.is_null()),
    };
    dentro && certo && existe
}

impl DefinicaoRecurso {
    /// Guarda `itens` (comandos e referências) de uma peça. O que eles usam de fora tem de ser entrada.
    pub fn de_peca(peca: &Peca, nome: &str, descricao: &str, itens: &[String], entradas: &[PedidoEntrada], publicados: Vec<PublicadoRecurso>) -> Res<DefinicaoRecurso> {
        if let Some(id) = itens.iter().find(|id| !peca.arvore.iter().any(|i| i.id == **id) && !peca.referencias.iter().any(|r| r.id == **id)) {
            return Err(erro(format!("item '{id}' não existe na peça")));
        }
        let mut arvore: Vec<Item> = peca.arvore.iter().filter(|i| itens.contains(&i.id)).cloned().collect();
        if arvore.is_empty() {
            return Err(erro("o recurso precisa de pelo menos um comando da árvore"));
        }
        if let Some(i) = arvore.iter().find(|i| matches!(i.comando, Comando::Ligacao { .. })) {
            return Err(erro(format!("'{}' é uma ligação estrutural, que ainda não entra em recurso de usuário", i.id)));
        }
        // o corpo é o da peça que recebe
        arvore.iter_mut().for_each(|i| i.corpo = None);
        let referencias = peca.referencias.iter().filter(|r| itens.contains(&r.id)).cloned().collect();
        let mut sub = Peca { id: "recurso".into(), nome: nome.into(), parametros: vec![], corpos: vec![], referencias, arvore, ativos: None, chapa: None, recursos: vec![] };
        let mut v = em_json(&sub)?;

        let mut lista: Vec<Entrada> = vec![];
        let mut cobertos: Vec<String> = vec![];
        for p in entradas {
            if p.nome.trim().is_empty() || lista.iter().any(|e| e.nome == p.nome) {
                return Err(erro(format!("entrada '{}': o nome falta ou está repetido", p.nome)));
            }
            let mut onde = vec![];
            let mut tipo = None;
            for o in &p.onde {
                let (ponta, t) = ponteiro(&sub, o)?;
                if !conferir_ponteiro(&v, &ponta, t) {
                    return Err(erro(format!("entrada '{}': '{o}' não existe nesse comando", p.nome)));
                }
                if tipo.is_some_and(|x| x != t) {
                    return Err(erro(format!("entrada '{}': os lugares pedem coisas diferentes", p.nome)));
                }
                if cobertos.contains(&ponta) {
                    return Err(erro(format!("'{o}' está em duas entradas")));
                }
                tipo = Some(t);
                cobertos.push(ponta.clone());
                onde.push(ponta);
            }
            let tipo = tipo.ok_or_else(|| erro(format!("entrada '{}': diga em `onde` que campo ela preenche", p.nome)))?;
            lista.push(Entrada { nome: p.nome.clone(), tipo, descricao: p.descricao.clone(), onde });
        }
        let coberto = |c: &str| cobertos.iter().any(|p| c == p || c.starts_with(&format!("{p}/")));

        let mut fora = BTreeSet::new();
        let mut nomes = BTreeSet::new();
        cada_texto("peca", &mut v, &mut |tipo, c, s| match tipo {
            _ if coberto(c) => {}
            Texto::Id if !local(c) && (c.contains("/comando/") || c.contains("/definicao/")) && !itens.contains(s) => {
                fora.insert(s.clone());
            }
            Texto::Id => {}
            Texto::Expressao => nomes.extend(usados(s)),
        });
        if !fora.is_empty() {
            return Err(erro(format!("o recurso usa {}, que fica fora dele: inclua em `itens` ou faça do campo uma entrada", fora.into_iter().collect::<Vec<_>>().join(", "))));
        }
        // aresta e face marcadas por ponto não acompanham a inserção
        for (n, i) in sub.arvore.iter().enumerate() {
            for campo in ["arestas", "aresta", "faces"] {
                let p = format!("/arvore/{n}/comando/{campo}");
                if v.pointer(&p).is_some_and(|x| x.as_array().is_some_and(|l| !l.is_empty())) && !coberto(&p) {
                    return Err(erro(format!("'{}' marca {campo} por ponto no espaço: faça de '{}.{campo}' uma entrada", i.id, i.id)));
                }
            }
        }

        // os parâmetros de que os itens dependem, direta ou indiretamente
        let mut fila: Vec<String> = nomes.iter().cloned().collect();
        while let Some(n) = fila.pop() {
            let p = peca.parametros.iter().find(|p| p.nome == n).ok_or_else(|| erro(format!("o parâmetro '{n}' não existe na peça")))?;
            for x in usados(&p.expressao) {
                if nomes.insert(x.clone()) {
                    fila.push(x);
                }
            }
        }
        sub.parametros = peca.parametros.iter().filter(|p| nomes.contains(&p.nome)).map(|p| Parametro { publicado: false, ..p.clone() }).collect();
        for p in &publicados {
            if !nomes.contains(&p.nome) {
                return Err(erro(format!("o recurso não usa o parâmetro '{}'; usa: {}", p.nome, if nomes.is_empty() { "nenhum".to_string() } else { nomes.iter().cloned().collect::<Vec<_>>().join(", ") })));
            }
        }
        Ok(DefinicaoRecurso { formato: FORMATO_RECURSO.into(), format_version: VERSAO_RECURSO, nome: nome.into(), descricao: descricao.into(), entradas: lista, publicados, peca: sub })
    }

    /// Lê e confere um `.fku`.
    pub fn ler(texto: &str) -> Res<DefinicaoRecurso> {
        let v: Value = serde_json::from_str(texto).map_err(|e| erro(format!("não é JSON: {e}")))?;
        if v["formato"] != FORMATO_RECURSO {
            return Err(erro("não é um recurso de usuário do Fenkra"));
        }
        match v["format_version"].as_u64() {
            Some(1) => {}
            Some(n) if n > u64::from(VERSAO_RECURSO) => return Err(erro(format!("o recurso é da versão {n}, de um Fenkra mais novo; este lê até a {VERSAO_RECURSO}"))),
            _ => return Err(erro("`format_version` falta ou não vale")),
        }
        conferir_peca(&v["peca"])?;
        let d: DefinicaoRecurso = serde_json::from_value(v.clone()).map_err(|e| erro(e.to_string()))?;
        for e in &d.entradas {
            if e.onde.is_empty() || e.onde.iter().any(|p| !conferir_ponteiro(&v["peca"], p, e.tipo)) {
                return Err(erro(format!("a entrada '{}' aponta para um campo que não existe", e.nome)));
            }
        }
        if let Some(p) = d.publicados.iter().find(|p| !d.peca.parametros.iter().any(|x| x.nome == p.nome)) {
            return Err(erro(format!("o parâmetro publicado '{}' não existe no recurso", p.nome)));
        }
        Ok(d)
    }

    /// Impressão da definição, para saber se uma inserção está desatualizada (FNV-1a de 64 bits: serve
    /// para notar mudança, não para segurança).
    pub fn impressao(&self) -> String {
        let t = serde_json::to_string(self).unwrap_or_default();
        format!("{:016x}", t.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)))
    }

    /// Os itens com os nomes da inserção `id` e as entradas no lugar.
    fn copia(&self, id: &str, entradas: &BTreeMap<String, Value>, valores: &BTreeMap<String, String>) -> Res<Peca> {
        if let Some(n) = entradas.keys().find(|n| !self.entradas.iter().any(|e| e.nome == **n)) {
            return Err(erro(format!("o recurso não tem a entrada '{n}'; tem: {}", self.entradas.iter().map(|e| e.nome.as_str()).collect::<Vec<_>>().join(", "))));
        }
        if let Some(e) = self.entradas.iter().find(|e| !entradas.contains_key(&e.nome)) {
            return Err(erro(format!("falta a entrada '{}' ({})", e.nome, serde_json::to_value(e.tipo).ok().and_then(|t| t.as_str().map(str::to_string)).unwrap_or_default())));
        }
        if let Some(n) = valores.keys().find(|n| !self.publicados.iter().any(|p| p.nome == **n)) {
            return Err(erro(format!("o recurso não publica o parâmetro '{n}'; publica: {}", self.publicados.iter().map(|p| p.nome.as_str()).collect::<Vec<_>>().join(", "))));
        }
        let ids: BTreeSet<&str> = self.peca.arvore.iter().map(|i| i.id.as_str()).chain(self.peca.referencias.iter().map(|r| r.id.as_str())).collect();
        let nomes: HashMap<String, String> = self.peca.parametros.iter().map(|p| (p.nome.clone(), format!("{id}_{}", p.nome))).collect();
        let mut v = em_json(&self.peca)?;
        cada_texto("peca", &mut v, &mut |tipo, c, s| match tipo {
            Texto::Id if !local(c) && ids.contains(s.as_str()) => *s = format!("{id}_{s}"),
            Texto::Id => {}
            Texto::Expressao => *s = trocar_nomes(s, &nomes),
        });
        // o valor de quem insere entra depois da troca: os nomes dele são os da peça
        for e in &self.entradas {
            for p in &e.onde {
                let valor = entradas[&e.nome].clone();
                match p.strip_suffix("/posicao") {
                    Some(cmd) if e.tipo == TipoEntrada::Posicao => {
                        let c = v.pointer_mut(cmd).ok_or_else(|| erro(format!("a entrada '{}' aponta para um campo que não existe", e.nome)))?;
                        if c["posicao"].is_object() {
                            c["posicao"]["origem"] = valor;
                        } else {
                            c["posicao"] = json!({ "origem": valor });
                        }
                    }
                    _ => *v.pointer_mut(p).ok_or_else(|| erro(format!("a entrada '{}' aponta para um campo que não existe", e.nome)))? = valor,
                }
            }
        }
        conferir_peca(&v).map_err(|e| erro(format!("entrada que não serve: {e}")))?;
        let mut peca: Peca = serde_json::from_value(v).map_err(|e| erro(e.to_string()))?;
        for p in &mut peca.parametros {
            p.nome = nomes[&p.nome].clone();
        }
        for (n, expr) in valores {
            if let Some(p) = peca.parametros.iter_mut().find(|p| p.nome == nomes[n]) {
                p.expressao = expr.clone();
            }
        }
        peca.arvore.iter_mut().for_each(|i| i.nome = format!("{} ({id})", i.nome));
        peca.referencias.iter_mut().for_each(|r| r.nome = format!("{} ({id})", r.nome));
        Ok(peca)
    }

    fn registro(&self, id: &str, arquivo: &str, entradas: &BTreeMap<String, Value>, valores: &BTreeMap<String, String>, copia: &Peca) -> InstanciaRecurso {
        let escritos = self.publicados.iter().filter_map(|p| copia.parametros.iter().find(|x| x.nome == format!("{id}_{}", p.nome)).map(|x| (p.nome.clone(), x.expressao.clone()))).collect();
        InstanciaRecurso {
            id: id.into(),
            recurso: arquivo.into(),
            definicao: self.impressao(),
            entradas: entradas.clone(),
            valores: valores.clone(),
            escritos,
            itens: copia.arvore.iter().map(|i| i.id.clone()).collect(),
            referencias: copia.referencias.iter().map(|r| r.id.clone()).collect(),
            parametros: copia.parametros.iter().map(|p| p.nome.clone()).collect(),
        }
    }

    /// Põe o recurso no fim da árvore de `peca`.
    pub fn inserir(&self, peca: &Peca, id: &str, arquivo: &str, entradas: &BTreeMap<String, Value>, valores: &BTreeMap<String, String>) -> Res<Peca> {
        if !identificador(id) {
            return Err(erro(format!("id '{id}': comece com letra e use só letras sem acento, números e _")));
        }
        if peca.recursos.iter().any(|r| r.id == id) {
            return Err(erro(format!("a peça já tem um recurso com o id '{id}'")));
        }
        let copia = self.copia(id, entradas, valores)?;
        let mut nova = peca.clone();
        nova.recursos.push(self.registro(id, arquivo, entradas, valores, &copia));
        encaixar(&mut nova, copia, [usize::MAX; 3])?;
        Ok(nova)
    }

    /// Refaz a inserção `id` com esta definição, no mesmo lugar da árvore. Entradas e valores ficam os
    /// de antes, trocados pelos informados; parâmetro mudado na peça depois de inserir também fica.
    pub fn atualizar(&self, peca: &Peca, id: &str, entradas: &BTreeMap<String, Value>, valores: &BTreeMap<String, String>) -> Res<Peca> {
        let n = peca.recursos.iter().position(|r| r.id == id).ok_or_else(|| erro(format!("a peça não tem o recurso '{id}'")))?;
        let antes = &peca.recursos[n];
        let mut e = antes.entradas.clone();
        e.retain(|k, _| self.entradas.iter().any(|x| x.nome == *k));
        e.extend(entradas.clone());
        let mut v = antes.valores.clone();
        for (k, escrito) in &antes.escritos {
            if let Some(p) = peca.parametros.iter().find(|p| p.nome == format!("{id}_{k}") && p.expressao != *escrito) {
                v.insert(k.clone(), p.expressao.clone());
            }
        }
        v.retain(|k, _| self.publicados.iter().any(|x| x.nome == *k));
        v.extend(valores.clone());

        let mut copia = self.copia(id, &e, &v)?;
        // cor, corpo, supressão e ocultação são de quem usa, não da definição
        for i in &mut copia.arvore {
            if let Some(a) = peca.arvore.iter().find(|a| a.id == i.id && antes.itens.contains(&a.id)) {
                (i.cor, i.corpo, i.suprimido, i.oculto) = (a.cor, a.corpo.clone(), a.suprimido, a.oculto);
            }
        }
        let mut nova = peca.clone();
        let lugar = [
            nova.parametros.iter().position(|p| antes.parametros.contains(&p.nome)).unwrap_or(usize::MAX),
            nova.referencias.iter().position(|r| antes.referencias.contains(&r.id)).unwrap_or(usize::MAX),
            nova.arvore.iter().position(|i| antes.itens.contains(&i.id)).unwrap_or(usize::MAX),
        ];
        nova.recursos[n] = self.registro(id, &antes.recurso, &e, &v, &copia);
        // o marcador da linha do tempo conta itens: o que sai e o que entra antes dele muda a conta
        if let Some(a) = &mut nova.ativos {
            let saem = peca.arvore.iter().take(*a).filter(|i| antes.itens.contains(&i.id)).count();
            let entram = if lugar[2] < *a { copia.arvore.len() } else { 0 };
            *a = *a - saem + entram;
        }
        nova.parametros.retain(|p| !antes.parametros.contains(&p.nome));
        nova.referencias.retain(|r| !antes.referencias.contains(&r.id));
        nova.arvore.retain(|i| !antes.itens.contains(&i.id));
        encaixar(&mut nova, copia, lugar)?;
        Ok(nova)
    }

    /// Parâmetro publicado fora da faixa da definição, com os valores calculados da peça.
    pub fn conferir_limites(&self, id: &str, vars: &HashMap<String, f64>) -> Res<()> {
        for p in &self.publicados {
            let Some(v) = vars.get(&format!("{id}_{}", p.nome)) else { continue };
            if p.minimo.is_some_and(|m| *v < m) || p.maximo.is_some_and(|m| *v > m) {
                let borda = |x: Option<f64>| x.map_or("sem limite".to_string(), |x| x.to_string());
                return Err(erro(format!("'{}' = {v} fica fora da faixa do recurso ({} a {})", p.nome, borda(p.minimo), borda(p.maximo))));
            }
        }
        Ok(())
    }
}

/// Encaixa a cópia nas três listas, a partir de `lugar` (parâmetros, referências, árvore).
fn encaixar(peca: &mut Peca, copia: Peca, lugar: [usize; 3]) -> Res<()> {
    let id_repetido = copia.arvore.iter().map(|i| &i.id).chain(copia.referencias.iter().map(|r| &r.id)).find(|id| peca.arvore.iter().any(|i| i.id == **id) || peca.referencias.iter().any(|r| r.id == **id) || peca.corpos.iter().any(|c| c.id == **id));
    if let Some(id) = id_repetido {
        return Err(erro(format!("a peça já tem um item '{id}': insira com outro id")));
    }
    if let Some(p) = copia.parametros.iter().find(|p| peca.parametros.iter().any(|x| x.nome == p.nome)) {
        return Err(erro(format!("a peça já tem um parâmetro '{}': insira com outro id", p.nome)));
    }
    let k = lugar[0].min(peca.parametros.len());
    drop(peca.parametros.splice(k..k, copia.parametros));
    let k = lugar[1].min(peca.referencias.len());
    drop(peca.referencias.splice(k..k, copia.referencias));
    let k = lugar[2].min(peca.arvore.len());
    drop(peca.arvore.splice(k..k, copia.arvore));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn troca_de_nomes_e_simultanea_e_por_palavra() {
        let n: HashMap<String, String> = [("d", "r1_d"), ("r1_d", "r1_r1_d")].into_iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        assert_eq!(trocar_nomes("d + dd * r1_d - sin(d)/2.5", &n), "r1_d + dd * r1_r1_d - sin(r1_d)/2.5");
        assert_eq!(trocar_nomes("", &n), "");
    }

    #[test]
    fn ids_de_esboco_ficam_e_os_da_arvore_sao_vistos() {
        let mut v = json!({ "id": "p", "nome": "p", "arvore": [
            { "id": "s", "nome": "s", "comando": { "tipo": "esboco", "plano": { "referencia": "pl" }, "pontos": [{ "id": "s", "x": 0, "y": 0 }], "curvas": [{ "id": "c", "geometria": { "tipo": "circulo", "centro": "s", "raio": 1 } }], "restricoes": [{ "tipo": "raio", "entidades": ["c"], "valor": "d/2" }] } },
            { "id": "e", "nome": "e", "comando": { "tipo": "extrusao", "esboco": "s", "operacao": "cortar", "termino": { "tipo": "cego", "distancia": "h" } } },
        ] });
        let (mut ids, mut exprs) = (vec![], vec![]);
        cada_texto("peca", &mut v, &mut |t, c, s| match t {
            Texto::Id if !local(c) => ids.push(s.clone()),
            Texto::Id => {}
            Texto::Expressao => exprs.push(s.clone()),
        });
        ids.sort();
        exprs.sort();
        // a peça, dois itens, o plano do esboço e o esboço da extrusão; os pontos e curvas, não
        assert_eq!(ids, ["e", "p", "pl", "s", "s"]);
        assert_eq!(exprs, ["d/2", "h"]);
    }
}
