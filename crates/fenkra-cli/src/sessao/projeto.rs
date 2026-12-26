// SPDX-License-Identifier: LGPL-2.1-or-later
//! O que liga as peças de um projeto pela sessão (B420): cor, valor publicado por uma peça e seguido por
//! outra ou pela montagem, e montagem reaberta do arquivo.
//!
//! Vínculo é gravado no `.fkp` da peça que recebe, como o aplicativo faz. `desfazer` volta a peça e a
//! montagem da sessão, e não arquivo: por isso quem regrava pede `sobrescrever`.

use super::{arquivo_de, campos, texto, validar, Modelo, Sessao};
use crate::montagem::Montagem;
use crate::{r6, ErroApi};
use fenkra_conversor::arvore::Corpo;
use fenkra_core::{Document, LinkedGeo};
use fenkra_montagem::links::{self, Gatilho};
use fenkra_montagem::load::{refresh_refs, PartCache};
use fenkra_montagem::solve::solve;
use fenkra_montagem::{Assembly, NodeKind};
use fenkra_solidos::{recompute, Status};
use serde_json::{json, Value};
use std::path::Path;

/// `[r, g, b]`, `"#rrggbb"` ou `null` (tira a cor própria).
pub(super) fn cor(args: &Value) -> Result<Option<[u8; 3]>, ErroApi> {
    let errada = || ErroApi::argumento("`cor` é [r, g, b] de 0 a 255, \"#rrggbb\", ou null para tirar");
    match args.get("cor") {
        None => Err(errada()),
        Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            let h = s.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit())).ok_or_else(errada)?;
            let n = u32::from_str_radix(h, 16).map_err(|_| errada())?;
            Ok(Some([(n >> 16) as u8, (n >> 8) as u8, n as u8]))
        }
        Some(Value::Array(l)) if l.len() == 3 => {
            let mut c = [0u8; 3];
            for (k, x) in l.iter().enumerate() {
                c[k] = x.as_u64().and_then(|n| u8::try_from(n).ok()).ok_or_else(errada)?;
            }
            Ok(Some(c))
        }
        Some(_) => Err(errada()),
    }
}

fn nome_valido(n: &str) -> bool {
    n.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !fenkra_core::expr::is_constant(n)
}

/// Comandos com erro, pelo nome.
fn com_erro(doc: &Document) -> Vec<String> {
    let r = recompute(doc);
    doc.features.iter().filter(|f| matches!(r.status.get(&f.id), Some(Status::Error(_)))).map(|f| f.name.clone()).collect()
}

impl Sessao {
    pub(super) fn colorir(&mut self, args: &Value) -> Result<Value, ErroApi> {
        campos(args, &["cor", "item", "componente"])?;
        let c = cor(args)?;
        if !args["componente"].is_null() {
            if !args["item"].is_null() {
                return Err(ErroApi::argumento("use `item` (da peça) ou `componente` (da montagem), não os dois"));
            }
            return self.mudar_montagem(|m, _| m.colorir(args, c));
        }
        let mut peca = self.peca()?.clone();
        let alvo = if args["item"].is_null() {
            match peca.corpos.first_mut() {
                Some(k) => k.cor = c,
                None => {
                    let id = Self::id_livre(&peca, "corpo");
                    peca.corpos.push(Corpo { id, nome: "Corpo 1".into(), cor: c });
                }
            }
            "peca".to_string()
        } else {
            let id = texto(args, "item")?;
            peca.arvore.iter_mut().find(|i| i.id == id).ok_or_else(|| ErroApi::argumento(format!("item '{id}' não existe; veja `arvore`")))?.cor = c;
            id
        };
        let v = serde_json::to_value(arquivo_de(&peca)).map_err(|e| ErroApi::novo("arvore", e.to_string()))?;
        self.trocar(Modelo::Arvore(validar(&v)?));
        Ok(json!({ "alvo": alvo, "cor": c }))
    }

    // ------------------------------------------------------------------ vínculo entre peças

    fn documento_da_pasta(&self, arquivo: &str) -> Result<Document, ErroApi> {
        let doc = Document::from_json(&self.pasta.ler_texto(arquivo, &["fkp"])?).map_err(|e| ErroApi::novo("leitura", format!("'{arquivo}': {e}")))?;
        if doc.formato_futuro() {
            return Err(ErroApi::novo("formato", format!("'{arquivo}' veio de um Fenkra mais novo")));
        }
        Ok(doc)
    }

    /// Valores que uma peça da pasta oferece às outras.
    pub(super) fn publicacoes(&self, args: &Value) -> Result<Value, ErroApi> {
        campos(args, &["arquivo"])?;
        let doc = self.documento_da_pasta(&texto(args, "arquivo")?)?;
        let lista: Vec<Value> = fenkra_solidos::publications(&doc)
            .into_iter()
            .map(|(nome, g)| match g {
                LinkedGeo::Value(v) => json!({ "nome": nome, "tipo": "valor", "valor": r6(v) }),
                _ => json!({ "nome": nome, "tipo": "geometria" }),
            })
            .collect();
        Ok(json!({ "publicacoes": lista }))
    }

    /// Valor publicado por `de` seguido por um parâmetro de `para` (outra peça) ou, sem `para`, da
    /// montagem em edição.
    pub(super) fn vincular(&mut self, args: &Value) -> Result<Value, ErroApi> {
        campos(args, &["de", "publicacao", "para", "parametro", "sobrescrever"])?;
        let de = texto(args, "de")?;
        let publicacao = texto(args, "publicacao")?;
        let parametro = args["parametro"].as_str().map(str::to_string);
        if let Some(p) = parametro.as_deref().filter(|p| !nome_valido(p)) {
            return Err(ErroApi::argumento(format!("parâmetro '{p}': o nome começa com letra ou _ e só tem letras sem acento, números e _")));
        }
        let origem = self.documento_da_pasta(&de)?;
        let valores: Vec<(String, f64)> = fenkra_solidos::publications(&origem).into_iter().filter_map(|(n, g)| if let LinkedGeo::Value(v) = g { Some((n, v)) } else { None }).collect();
        let v = valores.iter().find(|(n, _)| *n == publicacao).map(|(_, v)| *v).ok_or_else(|| {
            let tem: Vec<&str> = valores.iter().map(|(n, _)| n.as_str()).collect();
            ErroApi::novo("vinculo", format!("'{de}' não publica o valor '{publicacao}'; publica: {}", if tem.is_empty() { "nenhum".to_string() } else { tem.join(", ") }))
        })?;
        match args["para"].as_str() {
            None => self.mudar_montagem(|m, _| {
                if let Some(l) = m.asm.params_ligados.iter().find(|l| l.arquivo == de && l.publicacao == publicacao) {
                    return Ok(json!({ "parametro": l.nome, "valor": r6(v), "ja_existia": true }));
                }
                if let Some(p) = parametro.as_deref().filter(|p| m.asm.params.iter().any(|x| x.name == *p)) {
                    return Err(ErroApi::argumento(format!("a montagem já tem o parâmetro '{p}'; escolha outro nome")));
                }
                let mut nome = m.asm.importar_parametro(&de, &publicacao, v);
                if let Some(novo) = parametro {
                    m.asm.params.iter_mut().filter(|p| p.name == nome).for_each(|p| p.name = novo.clone());
                    m.asm.params_ligados.iter_mut().filter(|l| l.nome == nome).for_each(|l| l.nome = novo.clone());
                    nome = novo;
                }
                Ok(json!({ "parametro": nome, "valor": r6(v), "uso": "escreva o nome dele no `valor` de restringir ou de mover_junta" }))
            }),
            Some(para) => self.vincular_peca(&origem, &de, &publicacao, v, para, parametro, args["sobrescrever"].as_bool().unwrap_or(false)),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn vincular_peca(&mut self, origem: &Document, de: &str, publicacao: &str, v: f64, para: &str, parametro: Option<String>, sobrescrever: bool) -> Result<Value, ErroApi> {
        if !sobrescrever {
            return Err(ErroApi::novo("ja_existe", format!("o vínculo é gravado em '{para}'; peça `sobrescrever` para trocar o arquivo")));
        }
        let mut doc = self.documento_da_pasta(para)?;
        let caminho = self.pasta.para_ler(para, &["fkp"])?;
        let raiz = self.pasta.raiz().to_path_buf();
        if links::fecha_ciclo(&caminho, de, Some(&raiz)) {
            return Err(ErroApi::novo("vinculo", format!("'{de}' já depende de '{para}': o vínculo fecharia um ciclo")));
        }
        let antes = com_erro(&doc);
        let unidade = origem.params.iter().find(|p| p.name == publicacao).map(|p| p.unit);
        let existente = doc.external.iter().find(|e| e.path == de && e.publication == publicacao).map(|e| (e.id, e.target));
        let alvo = match existente {
            Some((ext, Some(alvo))) => {
                doc.refresh_link(ext, Some(LinkedGeo::Value(v)));
                alvo
            }
            _ => {
                let fonte = Path::new(de).file_stem().map_or_else(|| "origem".to_string(), |s| s.to_string_lossy().into_owned());
                doc.add_link(&fonte, de, publicacao, LinkedGeo::Value(v))
            }
        };
        let ligado = {
            let p = doc.params.iter_mut().find(|p| p.id == alvo).ok_or_else(|| ErroApi::novo("vinculo", "o parâmetro do vínculo não existe mais na peça"))?;
            if let Some(u) = unidade {
                p.unit = u;
            }
            p.name.clone()
        };
        // arquivo com acento ou começando por número dá um nome que a expressão não lê
        if !nome_valido(&ligado) {
            return Err(ErroApi::novo("vinculo", format!("o vínculo criaria o parâmetro '{ligado}', que não serve em expressão: dê a '{de}' um nome de arquivo sem acento e que comece com letra")));
        }
        if let Some(nome) = &parametro {
            match doc.params.iter_mut().find(|p| p.name == *nome) {
                Some(p) if p.id == alvo => {}
                Some(p) => p.expr = ligado.clone(),
                None => {
                    doc.add_param(nome, &ligado, unidade.unwrap_or(fenkra_core::Unit::Comprimento)).map_err(|e| ErroApi::novo("parametro", e.to_string()))?;
                    // o parâmetro novo lê o ligado, que foi criado antes dele
                }
            }
        }
        doc.eval_params().map_err(|e| ErroApi::novo("parametro", e.to_string()))?;
        let novos: Vec<String> = com_erro(&doc).into_iter().filter(|n| !antes.contains(n)).collect();
        if !novos.is_empty() {
            return Err(ErroApi::novo("vinculo", format!("com {publicacao} = {}, a peça '{para}' dá erro em: {}; nada foi gravado", r6(v), novos.join(", "))));
        }
        let conteudo = doc.to_json();
        self.pasta.gravar(para, &["fkp"], true, |p| std::fs::write(p, &conteudo).map_err(|e| ErroApi::novo("gravacao", e.to_string())))?;
        let montagem = self.reler_componentes(&[para.to_string()])?;
        let mut saida = json!({ "arquivo": para, "vinculo": ligado, "parametro": parametro.unwrap_or_else(|| ligado.clone()), "valor": r6(v) });
        if let Some(m) = montagem {
            saida["montagem"] = m;
        }
        Ok(saida)
    }

    /// Relê do disco as peças que mudaram e resolve a montagem com a forma nova.
    fn reler_componentes(&mut self, arquivos: &[String]) -> Result<Option<Value>, ErroApi> {
        let usa = |m: &Montagem| m.asm.nodes.iter().any(|n| matches!(&n.kind, NodeKind::Part { path } if arquivos.contains(path)));
        if !self.montagem.as_ref().is_some_and(usa) {
            return Ok(None);
        }
        for a in arquivos {
            let forma = self.forma_do_arquivo(a)?;
            self.formas.0.insert(a.clone(), forma);
        }
        let raiz = self.pasta.raiz().to_path_buf();
        self.mudar_montagem(|m, _| {
            refresh_refs(&mut m.asm, &mut PartCache::default(), Some(&raiz));
            let r = solve(&mut m.asm);
            Ok(crate::montagem::relatorio_solucao(m, &r))
        })
        .map(Some)
    }

    /// Todo caminho de vínculo dos componentes fica dentro da pasta: a atualização da biblioteca segue o
    /// que está escrito no arquivo, e o arquivo pode ter vindo de fora.
    fn conferir_origens(&self, asm: &Assembly) -> Result<(), ErroApi> {
        let raiz = self.pasta.raiz();
        for n in &asm.nodes {
            match &n.kind {
                NodeKind::Group => {}
                NodeKind::SubAssembly { .. } => return Err(ErroApi::novo("vinculo", format!("'{}' é um subconjunto: atualize os vínculos dele no aplicativo", n.name))),
                NodeKind::Part { path } => {
                    let peca = self.pasta.para_ler(path, &["fkp"])?;
                    let doc = self.documento_da_pasta(path)?;
                    for e in doc.external.iter().filter(|e| !e.path.is_empty()) {
                        let alvo = links::resolver(&peca, &e.path, Some(raiz));
                        let dentro = alvo.to_str().map(|t| self.pasta.para_ler(t, &["fkp", "fka"]));
                        match dentro {
                            Some(Ok(_)) => {}
                            // origem que sumiu é vínculo pendurado, e o relatório conta
                            Some(Err(e)) if e.codigo == "leitura" => {}
                            Some(Err(e)) => return Err(e),
                            None => return Err(ErroApi::novo("caminho_fora", format!("o vínculo '{}' de '{path}' tem um caminho que não é permitido", e.name))),
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Leva os valores publicados às peças e à montagem, e resolve de novo.
    pub(super) fn atualizar_vinculos(&mut self, args: &Value) -> Result<Value, ErroApi> {
        campos(args, &["sobrescrever"])?;
        let asm = self.montagem_mut()?.asm.clone();
        if args["sobrescrever"].as_bool() != Some(true) {
            return Err(ErroApi::novo("ja_existe", "atualizar regrava os .fkp que têm vínculo; peça `sobrescrever`"));
        }
        self.conferir_origens(&asm)?;
        let raiz = self.pasta.raiz().to_path_buf();
        let mut cache = PartCache::default();
        let rel = links::atualizar(&asm, Some(&raiz), &mut cache, Gatilho::Manual);
        let mudadas: Vec<String> = asm
            .nodes
            .iter()
            .filter_map(|n| if let NodeKind::Part { path } = &n.kind { Some(path.clone()) } else { None })
            .filter(|p| rel.pecas.contains(&raiz.join(p)))
            .collect();
        for a in &mudadas {
            let forma = self.forma_do_arquivo(a)?;
            self.formas.0.insert(a.clone(), forma);
        }
        let (atualizados, travados) = (rel.atualizados, rel.travados);
        let mut pendurados = rel.pendurados;
        self.mudar_montagem(|m, _| {
            let p = fenkra_montagem::parametros::atualizar(&mut m.asm, Some(&raiz), &mut cache);
            pendurados += p.pendurados.len();
            refresh_refs(&mut m.asm, &mut cache, Some(&raiz));
            let r = solve(&mut m.asm);
            let mut v = json!({ "vinculos_atualizados": atualizados, "travados": travados, "sem_origem": pendurados, "pecas_regravadas": mudadas, "parametros_da_montagem": p.mudaram, "solucao": crate::montagem::relatorio_solucao(m, &r) });
            v["status"] = json!(if !r.converged { "erro" } else if pendurados > 0 { "aviso" } else { "ok" });
            if !r.converged {
                v["mensagem"] = json!("os valores foram atualizados, mas a montagem não fecha com eles: veja `falhas`");
            } else if pendurados > 0 {
                v["mensagem"] = json!("há vínculo cuja peça ou publicação de origem não foi achada: ele ficou com o último valor");
            }
            Ok(v)
        })
    }

    /// Reabre uma montagem gravada na raiz da pasta, com restrições, juntas e acoplamentos.
    pub(super) fn abrir_montagem(&mut self, args: &Value) -> Result<Value, ErroApi> {
        campos(args, &["arquivo"])?;
        let arquivo = texto(args, "arquivo")?;
        let caminho = self.pasta.para_ler(&arquivo, &["fka"])?;
        if caminho.parent() != Some(self.pasta.raiz()) {
            return Err(ErroApi::novo("formato", "a montagem precisa estar na raiz da pasta do projeto: os caminhos dos componentes partem dela"));
        }
        let asm = Assembly::from_json(&self.pasta.ler_texto(&arquivo, &["fka"])?).map_err(|e| ErroApi::novo("leitura", format!("'{arquivo}': {e}")))?;
        if asm.formato_futuro() {
            return Err(ErroApi::novo("formato", format!("'{arquivo}' veio de um Fenkra mais novo")));
        }
        let mut formas: Vec<(String, fenkra_kernel::Shape)> = vec![];
        for n in &asm.nodes {
            match &n.kind {
                NodeKind::Group => {}
                NodeKind::SubAssembly { .. } => return Err(ErroApi::novo("formato", format!("'{}' é um subconjunto, e aqui só entram peças: abra a montagem no aplicativo", n.name))),
                NodeKind::Part { path } if formas.iter().any(|(p, _)| p == path) => {}
                NodeKind::Part { path } => formas.push((path.clone(), self.forma_do_arquivo(path)?)),
            }
        }
        self.historico.push((self.modelo.clone(), self.montagem.take()));
        self.formas.0.extend(formas);
        let m = Montagem::de_arquivo(asm);
        let v = m.estado(&self.formas);
        self.montagem = Some(m);
        Ok(v)
    }
}
