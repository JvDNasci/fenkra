// SPDX-License-Identifier: LGPL-2.1-or-later
//! B627: o que faltava na sessão (CLI e MCP) para uma estrutura metálica de ponta a ponta. Nada de
//! motor novo: a escada e o guarda-corpo saem de `st_acesso`, a análise de `st_portico` e a
//! verificação de `st_verifica_aco`, os mesmos da interface.
//!
//! `escada_guarda` e `soldar_juntas` são geradores: a sessão lembra o pedido e, quando um parâmetro
//! muda, apaga o que o pedido criou e refaz. É assim que degraus e cordões acompanham a altura.

use super::{arquivo_de, validar, Modelo, Sessao};
use crate::{r6, r6v, ErroApi};
use fenkra_conversor::arvore::{Canto, Comando, Membro};
use fenkra_core::{expr::eval_str, CornerMode, Document, FeatureKind, FitCut, FitFace, FitSlot, FitWall, Id, SectionKind};
use fenkra_solidos::st_coletor::{editar_em, Edicao};
use fenkra_solidos::st_acesso::*;
use fenkra_solidos::st_portico::{grupos_sem_apoio, modelo_das_barras, secao_do_membro, Portico, Resultado, Sistema};
use fenkra_solidos::st_verifica_aco as va;
use fenkra_solidos::structural::kind_label;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

/// Pedido lembrado e os itens da árvore que ele criou.
#[derive(Clone)]
pub(crate) struct Gerador {
    pub comando: &'static str,
    pub args: Value,
    pub itens: Vec<String>,
}

type V3 = [f64; 3];

fn soma(a: V3, b: V3, k: f64) -> V3 {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}
fn sub(a: V3, b: V3) -> V3 {
    soma(a, b, -1.)
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norma(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// Número, ou expressão com os parâmetros da peça.
fn numero(v: &Value, vars: &HashMap<String, f64>, chave: &str, padrao: f64) -> Result<f64, ErroApi> {
    match v {
        Value::Null => Ok(padrao),
        Value::Number(n) => Ok(n.as_f64().unwrap_or(padrao)),
        Value::String(s) => eval_str(s, vars).map_err(|e| ErroApi::argumento(format!("`{chave}`: {e}"))),
        _ => Err(ErroApi::argumento(format!("`{chave}` é um número ou uma expressão"))),
    }
}

fn ponto(v: &Value, vars: &HashMap<String, f64>, chave: &str) -> Result<V3, ErroApi> {
    let l = v.as_array().filter(|l| l.len() == 3).ok_or_else(|| ErroApi::argumento(format!("`{chave}` é [x, y, z]")))?;
    Ok([numero(&l[0], vars, chave, 0.)?, numero(&l[1], vars, chave, 0.)?, numero(&l[2], vars, chave, 0.)?])
}

fn nomes(v: &Value) -> Vec<String> {
    match v {
        Value::String(s) => vec![s.clone()],
        Value::Array(l) => l.iter().filter_map(|x| x.as_str().map(str::to_string)).collect(),
        _ => vec![],
    }
}

fn secao_do_formato(k: SectionKind) -> &'static str {
    use SectionKind::*;
    match k {
        TuboRedondo => "tubo_redondo",
        TuboQuadrado => "tubo_quadrado",
        TuboRetangular => "tubo_retangular",
        BarraChata => "barra_chata",
        BarraRedonda => "barra_redonda",
        BarraQuadrada => "barra_quadrada",
        PerfilI => "perfil_i",
        PerfilU => "perfil_u",
        Cantoneira => "cantoneira",
        PerfilT => "perfil_t",
        PerfilUe => "perfil_ue",
        PerfilZe => "perfil_ze",
        PerfilRanhurado => "perfil_ranhurado",
    }
}

/// Lê de `args` a edição pedida e recusa valor que não existe, dizendo o que vale.
fn edicao_pedida(args: &Value, vars: &HashMap<String, f64>) -> Result<Edicao, ErroApi> {
    fn opcao<T: Copy>(args: &Value, chave: &str, valores: &[(&str, T)]) -> Result<Option<T>, ErroApi> {
        if args[chave].is_null() {
            return Ok(None);
        }
        let dado = args[chave].as_str().unwrap_or_default();
        valores.iter().find(|v| v.0 == dado).map(|v| Some(v.1)).ok_or_else(|| ErroApi::argumento(format!("`{chave}` é um destes: {}", valores.iter().map(|v| v.0).collect::<Vec<_>>().join(", "))))
    }
    let conta = |chave: &str| -> Result<Option<String>, ErroApi> {
        let v = &args[chave];
        if v.is_null() {
            return Ok(None);
        }
        numero(v, vars, chave, 0.)?;
        Ok(Some(v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())))
    };
    let inteiro = |chave: &str, maximo: u64| -> Result<Option<u8>, ErroApi> {
        match &args[chave] {
            Value::Null => Ok(None),
            v => v.as_u64().filter(|n| *n <= maximo).map(|n| Some(n as u8)).ok_or_else(|| ErroApi::argumento(format!("`{chave}` é um inteiro de 0 a {maximo}"))),
        }
    };
    let espelhar = match &args["espelhar"] {
        Value::Null => None,
        v => Some(v.as_bool().ok_or_else(|| ErroApi::argumento("`espelhar` é true ou false"))?),
    };
    let perfil = match (args["designacao"].as_str(), args["familia"].as_str()) {
        (None, None) => None,
        (None, Some(_)) => return Err(ErroApi::argumento("informe `designacao` junto de `familia`")),
        (Some(d), familia) => {
            let achados: Vec<_> = crate::biblioteca::perfis()
                .into_iter()
                .filter(|f| familia.is_none_or(|n| f.name == n))
                .filter_map(|f| {
                    let i = f.sizes.iter().position(|t| t.0 == d)?;
                    Some((f, i))
                })
                .collect();
            if achados.len() > 1 {
                return Err(ErroApi::argumento(format!("'{d}' existe em mais de uma família; informe `familia`: {}", achados.iter().map(|x| x.0.name.as_str()).collect::<Vec<_>>().join(", "))));
            }
            Some(achados.into_iter().next().ok_or_else(|| ErroApi::argumento(format!("a designação '{d}' não está no catálogo; use biblioteca para consultar")))?)
        }
    };
    Ok(Edicao {
        perfil,
        angulo: conta("angulo")?,
        espelhar,
        ancora: inteiro("ancoragem", 9)?,
        canto: opcao(args, "canto", &[("nenhum", CornerMode::Nenhum), ("meia_esquadria", CornerMode::MeiaEsquadria), ("aparar", CornerMode::Aparar), ("encaixe", CornerMode::Encaixe)])?,
        folga: conta("folga")?,
        corte: opcao(args, "corte", &[("booleana", FitCut::Boolean), ("normal", FitCut::Normal)])?,
        parede: opcao(args, "parede", &[("auto", FitWall::Auto), ("externa", FitWall::Outer), ("interna", FitWall::Inner), ("media", FitWall::Middle)])?,
        face: opcao(args, "face", &[("externa", FitFace::Outer), ("meio", FitFace::Middle), ("interna", FitFace::Inner)])?,
        rasgo: opcao(args, "rasgo", &[("nenhum", FitSlot::Nenhum), ("externo", FitSlot::Externo), ("interno", FitSlot::Interno), ("externo_menos_parede", FitSlot::ExternoMenosParede)])?,
        ordem: inteiro("ordem", 99)?,
    })
}

/// A mesma edição num item de membro do formato aberto.
fn editar_item(m: &mut Membro, e: &Edicao) -> Result<(), ErroApi> {
    let formato = |v: Value| ErroApi::novo("arvore", format!("valor fora do formato da árvore: {v}"));
    if let Some((f, i)) = &e.perfil {
        let secao = json!(secao_do_formato(f.kind));
        m.secao = serde_json::from_value(secao.clone()).map_err(|_| formato(secao))?;
        let (nome, cotas) = &f.sizes[*i];
        m.familia = f.name.clone();
        m.designacao = nome.clone();
        m.cotas = cotas.iter().map(|v| format!("{v}")).collect();
    }
    if let Some(a) = &e.angulo {
        m.angulo = a.clone();
    }
    m.espelhar = e.espelhar.unwrap_or(m.espelhar);
    m.ancoragem = e.ancora.unwrap_or(m.ancoragem);
    if let Some(c) = e.canto {
        m.canto = match c {
            CornerMode::Nenhum => Canto::Nenhum,
            CornerMode::Aparar => Canto::Aparar,
            CornerMode::Encaixe => Canto::Encaixe,
            CornerMode::MeiaEsquadria | CornerMode::Dobra => Canto::MeiaEsquadria,
        };
    }
    if let Some(g) = &e.folga {
        m.folga = g.clone();
    }
    if e.muda_o_encaixe() {
        let mut fit = m.encaixe.unwrap_or_default();
        e.encaixe_em(&mut fit);
        m.encaixe = (!fit.e_padrao()).then_some(fit);
    }
    Ok(())
}

/// Comandos de membro cujo nome (ou começo de nome) está na lista.
fn membros_por_nome(doc: &Document, lista: &[String]) -> Result<Vec<Id>, ErroApi> {
    let mut out = vec![];
    for n in lista {
        let antes = out.len();
        let membros = || doc.features.iter().filter(|f| matches!(f.kind, FeatureKind::StructMember(_)));
        // o nome inteiro manda; sem nenhum, vale o começo do nome
        let exato = membros().any(|f| f.name == *n);
        out.extend(membros().filter(|f| if exato { f.name == *n } else { f.name.starts_with(n.as_str()) }).map(|f| f.id));
        if out.len() == antes {
            return Err(ErroApi::argumento(format!("nenhum membro se chama '{n}'")));
        }
    }
    Ok(out)
}

impl Sessao {
    pub(super) fn variaveis(&mut self) -> Result<HashMap<String, f64>, ErroApi> {
        let c = self.calcular()?;
        c.doc.eval_params().map_err(|e| ErroApi::novo("parametro", e.to_string()))
    }

    /// Acrescenta vários itens de uma vez: um recálculo só e um passo de desfazer só.
    fn adicionar_lote(&mut self, base: &str, itens: Vec<(String, Value)>) -> Result<Vec<String>, ErroApi> {
        let mut v = serde_json::to_value(arquivo_de(self.peca()?)).map_err(|e| ErroApi::novo("arvore", e.to_string()))?;
        let mut usados: Vec<String> = self.peca()?.arvore.iter().map(|i| i.id.clone()).collect();
        let mut ids = vec![];
        let mut n = 1;
        for (nome, mut comando) in itens {
            while usados.contains(&format!("{base}{n}")) {
                n += 1;
            }
            let id = format!("{base}{n}");
            usados.push(id.clone());
            fenkra_conversor::arvore::numeros_em_texto("comando", &mut comando);
            v["pecas"][0]["arvore"].as_array_mut().expect("a árvore é uma lista").push(json!({ "id": id, "nome": nome, "comando": comando }));
            ids.push(id);
        }
        let nova = validar(&v)?;
        fenkra_conversor::arvore::ler_peca_com(&nova, &mut self.cache).map_err(|e| ErroApi::novo("arvore", e.to_string()))?;
        self.trocar(Modelo::Arvore(nova));
        Ok(ids)
    }

    /// Refaz os geradores depois de um parâmetro mudar. O que foi desfeito não volta.
    pub(super) fn refazer_geradores(&mut self) -> Result<Vec<String>, ErroApi> {
        // peça fora do formato aberto muda parâmetro, mas não ganha item: não há o que refazer
        if self.geradores.is_empty() || self.peca().is_err() {
            return Ok(vec![]);
        }
        let antigos = std::mem::take(&mut self.geradores);
        let marca = self.historico.len();
        // primeiro sai tudo o que os pedidos criaram: cordão velho, no lugar antigo, não vale para pular junta
        let mut limpa = self.peca()?.clone();
        let vivos: Vec<Gerador> = antigos.into_iter().filter(|g| !g.itens.is_empty() && g.itens.iter().all(|id| limpa.arvore.iter().any(|i| i.id == *id))).collect();
        let mut feitos = vec![];
        // a ordem da árvore de antes: um furo feito depois da escada tem de continuar depois dela
        let ordem: Vec<String> = limpa.arvore.iter().map(|i| i.id.clone()).collect();
        if !vivos.is_empty() {
            limpa.arvore.retain(|i| !vivos.iter().any(|g| g.itens.contains(&i.id)));
            self.trocar(Modelo::Arvore(limpa));
        }
        for g in vivos {
            match g.comando {
                "escada_guarda" => self.escada_guarda(&g.args)?,
                _ => self.soldar_juntas(&g.args)?,
            };
            feitos.push(g.comando.to_string());
        }
        if !feitos.is_empty() {
            let mut peca = self.peca()?.clone();
            // item novo (um degrau ou cordão a mais) fica junto do anterior do mesmo lote
            let mut anterior = 0;
            let mut com_chave: Vec<_> = std::mem::take(&mut peca.arvore)
                .into_iter()
                .map(|i| {
                    anterior = ordem.iter().position(|id| *id == i.id).unwrap_or(anterior);
                    (anterior, i)
                })
                .collect();
            com_chave.sort_by_key(|(k, _)| *k);
            peca.arvore = com_chave.into_iter().map(|(_, i)| i).collect();
            self.trocar(Modelo::Arvore(peca));
        }
        self.historico.truncate(marca);
        Ok(feitos)
    }

    /// Escada ou guarda-corpo de plataforma pelo gerador da interface (B136), conferido na NR-12.
    pub(super) fn escada_guarda(&mut self, args: &Value) -> Result<Value, ErroApi> {
        let vars = self.variaveis()?;
        let n = |k: &str, p: f64| numero(&args[k], &vars, k, p);
        let mut gc = GuardaCorpo::default();
        gc.altura = n("guarda_altura", gc.altura)?;
        gc.intermediario = n("intermediario", gc.intermediario)?;
        gc.rodape = n("rodape", gc.rodape)?;
        gc.vao_montantes = n("vao_montantes", gc.vao_montantes)?;
        // montante de tubo quadrado: tem face plana para soldar na viga ou na longarina
        if !args["montante"].is_null() {
            let lado = n("montante", 40.)?;
            gc.montante = Perfil::novo("Tubo quadrado", &format!("{lado}x{lado}x2"), SectionKind::TuboQuadrado, &[lado, 2.]);
        }
        let com_guarda = args["guarda"].as_bool().unwrap_or(true);
        let mut origem = if args["origem"].is_null() { [0.; 3] } else { ponto(&args["origem"], &vars, "origem")? };
        let giro = n("giro", 0.)?;
        let prefixo = args["prefixo"].as_str().unwrap_or("").to_string();
        let (pecas, avisos, medidas) = match args["modo"].as_str().unwrap_or("escada") {
            "escada" => {
                let mut e = Escada { guarda: com_guarda.then(|| gc.clone()), ..Escada::default() };
                e.altura = n("altura", e.altura)?;
                e.largura = n("largura", e.largura)?;
                e.espelho_max = n("espelho_max", e.espelho_max)?;
                e.descanso = n("descanso", e.descanso)?;
                if !args["piso"].is_null() {
                    e.piso = Some(n("piso", 250.)?);
                }
                if args["tipo"].as_str() == Some("sem_espelho") {
                    e.tipo = TipoEscada::SemEspelho;
                }
                let (d, p) = pecas_escada(&e).map_err(|m| ErroApi::novo("escada", m))?;
                let v = verificar(&e, &d);
                // `chegada`: o gerador acha a origem pelo último bocel, que muda com a altura
                if !args["chegada"].is_null() {
                    let c = ponto(&args["chegada"], &vars, "chegada")?;
                    let fim = *linha_dos_bocéis(&e, &d, 0.).last().expect("a linha tem pontos");
                    origem = sub(c, posicionar(fim, [0.; 3], giro));
                }
                let medidas = json!({ "degraus": d.espelhos, "espelho": r6(d.h), "piso": r6(d.g), "angulo": r6(d.angulo), "comprimento_em_planta": r6(d.comprimento), "lances": d.lances, "largura": e.largura });
                (p, v, medidas)
            }
            "guarda" => {
                let borda: Vec<V3> = args["borda"].as_array().ok_or_else(|| ErroApi::argumento("`borda` é a lista de pontos [x, y, z] do piso"))?.iter().map(|p| ponto(p, &vars, "borda")).collect::<Result<_, _>>()?;
                let p = guarda_corpo(&borda, args["fora_direita"].as_bool().unwrap_or(false), &gc, "Guarda-corpo: ");
                (p, verificar_guarda(&gc), Value::Null)
            }
            m => return Err(ErroApi::argumento(format!("`modo` é escada ou guarda, não '{m}'"))),
        };
        // o rodapé da escada pode sobrar nas duas pontas para ser aparado na vertical
        let sobra = n("sobra_rodape", 0.)?;
        let pecas: Vec<Peca> = pecas
            .into_iter()
            .map(|mut p| {
                if sobra > 0. && p.papel.ends_with("rodapé") {
                    for l in &mut p.linhas {
                        let k = l.len();
                        for (i, j) in [(0, 1), (k - 1, k - 2)] {
                            let d: V3 = [l[i][0] - l[j][0], l[i][1] - l[j][1], l[i][2] - l[j][2]];
                            let c = d.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-9);
                            l[i] = [l[i][0] + d[0] / c * sobra, l[i][1] + d[1] / c * sobra, l[i][2] + d[2] / c * sobra];
                        }
                    }
                }
                p
            })
            .collect();
        // `somente`: a estrutura da escada ou o guarda-corpo dela, para aparar a estrutura antes do guarda-corpo
        let somente = args["somente"].as_str();
        if !matches!(somente, None | Some("estrutura") | Some("guarda")) {
            return Err(ErroApi::argumento("`somente` é estrutura ou guarda"));
        }
        let itens: Vec<(String, Value)> = pecas
            .iter()
            // o rodapé vai com a estrutura: é aparado junto com as longarinas
            .filter(|p| somente.is_none_or(|s| (p.papel.starts_with("Guarda-corpo") && !p.papel.ends_with("rodapé")) == (s == "guarda")))
            .map(|p| {
                let caminhos: Vec<Value> = p.linhas.iter().map(|l| json!({ "pontos": l.iter().map(|v| r6v(posicionar(*v, origem, giro))).collect::<Vec<_>>() })).collect();
                let canto = match p.canto() {
                    CornerMode::Encaixe => "encaixe",
                    CornerMode::MeiaEsquadria => "meia_esquadria",
                    _ => "nenhum",
                };
                let mut comando = json!({
                    "tipo": "membro", "caminhos": caminhos, "secao": secao_do_formato(p.perfil.kind),
                    "cotas": p.perfil.dims.iter().map(|v| v.to_string()).collect::<Vec<_>>(),
                    "familia": p.perfil.familia, "designacao": p.perfil.designacao, "ancoragem": p.ancora, "canto": canto,
                });
                if let Some(m) = args["material"].as_str() {
                    comando["material"] = json!(m);
                }
                (format!("{prefixo}{}", p.papel), comando)
            })
            .collect();
        let ids = self.adicionar_lote("acesso", itens)?;
        self.geradores.push(Gerador { comando: "escada_guarda", args: args.clone(), itens: ids.clone() });
        let fora = avisos.iter().filter(|a| a.fora).count();
        // uma linha que não gera sólido não pode passar calada
        let feitos: Vec<String> = self.peca()?.arvore.iter().map(|i| i.id.clone()).collect();
        let c = self.calcular()?;
        let com_problema: Vec<Value> = c
            .doc
            .features
            .iter()
            .zip(&feitos)
            .filter(|(_, id)| ids.contains(id))
            .filter_map(|(f, id)| match c.r.status.get(&f.id) {
                Some(fenkra_solidos::Status::Ok) | None => None,
                Some(s) => Some(json!({ "id": id, "nome": f.name, "motivo": format!("{s:?}") })),
            })
            .collect();
        Ok(json!({
            "itens": ids, "medidas": medidas, "com_problema": com_problema,
            "guarda_corpo": if com_guarda { json!({ "altura": gc.altura, "intermediario": gc.intermediario, "rodape": gc.rodape }) } else { Value::Null },
            "nr12": { "atende": fora == 0, "apontamentos": avisos.iter().map(|a| json!({ "item": a.item, "texto": a.texto, "fora": a.fora })).collect::<Vec<_>>() },
            "aviso": "conferidos só os itens geométricos do Anexo III da NR-12; não substitui o engenheiro",
        }))
    }

    /// B490: perfil, orientação e encaixe de vários membros de uma vez. O que não for dado fica como está.
    pub(super) fn editar_membros(&mut self, args: &Value) -> Result<Value, ErroApi> {
        super::campos(args, &["membros", "designacao", "familia", "angulo", "espelhar", "ancoragem", "canto", "folga", "corte", "parede", "face", "rasgo", "ordem"])?;
        let lista = nomes(&args["membros"]);
        if lista.is_empty() {
            return Err(ErroApi::argumento("diga em `membros` o nome (ou o começo do nome) dos membros a mudar"));
        }
        let doc = self.calcular()?.doc.clone();
        let ids = membros_por_nome(&doc, &lista)?;
        let e = edicao_pedida(args, &self.variaveis()?)?;
        if e.vazia() {
            return Err(ErroApi::argumento("nada para mudar: informe designacao, angulo, espelhar, ancoragem, canto, folga, corte, parede, face, rasgo ou ordem"));
        }
        let (novo, mudados) = match self.modelo.clone() {
            Some(Modelo::Documento(mut d)) => {
                let n = editar_em(&mut d, &ids, &e);
                (Modelo::Documento(d), n)
            }
            _ => {
                let mut peca = self.peca()?.clone();
                let mut n = 0;
                for item in &mut peca.arvore {
                    let Comando::Membro(m) = &mut item.comando else { continue };
                    if lista.iter().any(|x| item.nome.starts_with(x.as_str())) {
                        editar_item(m, &e)?;
                        n += 1;
                    }
                }
                let v = serde_json::to_value(arquivo_de(&peca)).map_err(|e| ErroApi::novo("arvore", e.to_string()))?;
                (Modelo::Arvore(validar(&v)?), n)
            }
        };
        if mudados == 0 {
            return Err(ErroApi::argumento("nenhum comando de membro da árvore tem esses nomes"));
        }
        self.trocar(novo);
        // o que não recalcula é dito, e `desfazer` volta
        let c = self.calcular()?;
        let com_problema: Vec<Value> = c
            .doc
            .features
            .iter()
            .filter_map(|f| match c.r.status.get(&f.id) {
                Some(fenkra_solidos::Status::Error(m)) => Some(json!({ "nome": f.name, "erro": m })),
                Some(fenkra_solidos::Status::Warning(m)) => Some(json!({ "nome": f.name, "aviso": m })),
                _ => None,
            })
            .collect();
        Ok(json!({ "mudados": mudados, "com_problema": com_problema, "observacao": "cantos com regra própria continuam com a deles; membros criados por escada_guarda voltam ao pedido do gerador quando um parâmetro muda" }))
    }

    /// Cordões de filete onde a ponta dos membros `de` encosta nos membros `em`, ou (sem `em`) na chapa
    /// sob o pé. Um cordão por junta.
    pub(super) fn soldar_juntas(&mut self, args: &Value) -> Result<Value, ErroApi> {
        let doc = self.calcular()?.doc.clone();
        let vars = self.variaveis()?;
        let perna = numero(&args["perna"], &vars, "perna", 5.)?;
        let de = membros_por_nome(&doc, &nomes(&args["de"]))?;
        let em = if args["em"].is_null() { vec![] } else { membros_por_nome(&doc, &nomes(&args["em"]))? };
        let quadros = |ids: &[Id]| ids.iter().flat_map(|id| fenkra_solidos::st_frames::member_frames(&doc, *id).into_iter().map(|f| (*id, f))).collect::<Vec<_>>();
        let (qa, qb) = (quadros(&de), quadros(&em));
        // cordões que já existem (à mão ou de uma ligação): a junta deles não é soldada de novo
        let ja: Vec<V3> = {
            let c = self.calcular()?;
            c.doc
                .features
                .iter()
                .filter_map(|f| match &f.kind {
                    FeatureKind::StructWeld(w) => Some(w),
                    _ => None,
                })
                .flat_map(|w| w.faces.iter().take(w.split).copied())
                .collect()
        };
        // a ponta presa por uma ligação (placa de base, emenda...) já tem a solda dela
        let ligadas: Vec<(Id, usize, bool)> = fenkra_solidos::ligacoes::juntas_com_ligacao(&doc).into_iter().flat_map(|(_, a, b)| [Some(a), b].into_iter().flatten()).map(|r| (r.membro, r.trecho as usize, r.fim)).collect();
        let soldada = |p: V3, u: V3, alcance: f64, raio: f64| {
            ja.iter().any(|x| {
                let d = sub(*x, p);
                let t = dot(d, u);
                (-1. ..=alcance).contains(&t) && norma(soma(d, u, -t)) <= raio
            })
        };
        let mut puladas = 0;
        let mut itens = vec![];
        for (ida, a) in &qa {
            let raio = a.w.hypot(a.h) / 2. + 1.;
            if args["em"].is_null() {
                // pé sobre a chapa de base: só a ponta de baixo de quem é vertical
                if a.z[2].abs() < 0.99 {
                    continue;
                }
                let (p, u) = if a.start[2] < a.end[2] { (a.start, [0., 0., 1.]) } else { (a.end, [0., 0., 1.]) };
                let p = a.no_centro(p);
                if ligadas.contains(&(*ida, a.line, a.start[2] > a.end[2])) || soldada(p, u, 105., raio) {
                    puladas += 1;
                    continue;
                }
                let q = soma(p, u, 80.);
                let lados = [soma(q, a.x, a.w / 2.), soma(q, a.x, -a.w / 2.), soma(q, a.y, a.h / 2.), soma(q, a.y, -a.h / 2.)];
                itens.push((format!("Solda do pé {}", itens.len() + 1), lados.to_vec(), soma(p, a.x, a.w / 2. + 8.)));
                continue;
            }
            for (fim, p, u) in [(false, a.start, a.z), (true, a.end, [-a.z[0], -a.z[1], -a.z[2]])] {
                // o apoio em cujo eixo a ponta cai; no canto, o pilar antes da viga (que para na face dele)
                let apoios = qb.iter().filter(|(idb, b)| {
                    let d = sub(b.end, b.start);
                    let l = norma(d);
                    if idb == ida && b.line == a.line || l < 1. || dot(u, b.z).abs() > 0.95 {
                        return false;
                    }
                    let t = dot(sub(p, b.start), d) / (l * l);
                    // a ponta está dentro (ou na face) da seção do apoio, e não só sobre a linha dele
                    let r = sub(a.no_centro(p), b.no_centro(soma(b.start, d, t)));
                    (-0.001..=1.001).contains(&t) && dot(r, b.x).abs() <= b.w / 2. + 1. && dot(r, b.y).abs() <= b.h / 2. + 1.
                });
                let achado = apoios.min_by_key(|(_, b)| u8::from(b.z[2].abs() < 0.9));
                let Some((_, b)) = achado else { continue };
                // face do apoio que olha para quem chega
                let (cx, cy) = (dot(u, b.x), dot(u, b.y));
                let (n, meia) = if cx.abs() >= cy.abs() { ([b.x[0] * cx.signum(), b.x[1] * cx.signum(), b.x[2] * cx.signum()], b.w / 2.) } else { ([b.y[0] * cy.signum(), b.y[1] * cy.signum(), b.y[2] * cy.signum()], b.h / 2.) };
                let un = dot(u, n).max(0.2);
                // quanto falta, ao longo da barra, para a ponta dela chegar à face do apoio: com o apoio
                // ancorado pelo topo, a linha guia passa longe do meio dele
                let d = sub(b.end, b.start);
                let t = dot(sub(p, b.start), d) / dot(d, d);
                let no_apoio = b.no_centro(soma(b.start, d, t));
                let folga = ((meia + dot(sub(no_apoio, a.no_centro(p)), n)) / un).max(0.);
                // o cordão fica onde a seção está, não na linha guia (ancoragem pelo topo, por exemplo)
                let pc = a.no_centro(p);
                if ligadas.contains(&(*ida, a.line, fim)) || soldada(pc, u, folga + a.w.max(a.h) + 45., raio) {
                    puladas += 1;
                    continue;
                }
                let q = soma(pc, u, folga + a.w.max(a.h) + 20.);
                let lados = [soma(q, a.x, a.w / 2.), soma(q, a.x, -a.w / 2.), soma(q, a.y, a.h / 2.), soma(q, a.y, -a.h / 2.)];
                // ponto na face do apoio, ao lado da seção que chega e dentro do comprimento dele
                let ate_fim = norma(sub(b.end, p));
                let ate_ini = norma(sub(b.start, p));
                let sentido = if ate_fim >= ate_ini { 1. } else { -1. };
                let ao_lado = (a.w.max(a.h) / 2. + 12.).min(ate_fim.max(ate_ini) * 0.5);
                let na_face = soma(soma(no_apoio, n, meia), b.z, sentido * ao_lado);
                itens.push((format!("Solda {}", itens.len() + 1), lados.to_vec(), na_face));
            }
        }
        if itens.is_empty() && puladas == 0 {
            return Err(ErroApi::novo("sem_junta", "nenhuma ponta de `de` encosta nos apoios de `em`"));
        }
        if itens.is_empty() {
            return Ok(json!({ "juntas": 0, "puladas_ja_soldadas": puladas, "perna": perna, "com_problema": [] }));
        }
        let prefixo = args["prefixo"].as_str().unwrap_or("");
        // a expressão do pedido fica no cordão, ligada ao parâmetro
        let expressao = args["perna"].as_str().map(str::to_string).unwrap_or_else(|| perna.to_string());
        let comandos: Vec<(String, Value)> = itens
            .into_iter()
            .map(|(nome, lados, face)| {
                (format!("{prefixo}{nome}"), json!({ "tipo": "solda", "faces1": lados.iter().map(|p| r6v(*p)).collect::<Vec<_>>(), "faces2": [r6v(face)], "perna": expressao }))
            })
            .collect();
        let mut ids = self.adicionar_lote("junta", comandos)?;
        // cordão que o programa não consegue formar sai da árvore e vai relatado: item em erro não fica
        let arvore: Vec<String> = self.peca()?.arvore.iter().map(|i| i.id.clone()).collect();
        let c = self.calcular()?;
        let sem_cordao: Vec<(String, String, String)> = c
            .doc
            .features
            .iter()
            .zip(&arvore)
            .filter(|(_, id)| ids.contains(id))
            .filter_map(|(f, id)| match c.r.status.get(&f.id) {
                Some(fenkra_solidos::Status::Error(m)) => Some((id.clone(), f.name.clone(), m.clone())),
                _ => None,
            })
            .collect();
        if !sem_cordao.is_empty() {
            let mut limpa = self.peca()?.clone();
            limpa.arvore.retain(|i| !sem_cordao.iter().any(|(id, ..)| *id == i.id));
            ids.retain(|id| !sem_cordao.iter().any(|(x, ..)| x == id));
            self.modelo = Some(Modelo::Arvore(limpa));
            self.calculado = None;
        }
        let sem_cordao: Vec<Value> = sem_cordao.into_iter().map(|(_, nome, m)| json!({ "nome": nome, "motivo": m })).collect();
        self.geradores.push(Gerador { comando: "soldar_juntas", args: args.clone(), itens: ids.clone() });
        let c = self.calcular()?;
        let falhas: Vec<Value> = c
            .doc
            .features
            .iter()
            .filter(|f| matches!(f.kind, FeatureKind::StructWeld(_)))
            .filter_map(|f| match c.r.status.get(&f.id) {
                Some(fenkra_solidos::Status::Error(m) | fenkra_solidos::Status::Warning(m)) => Some(json!({ "nome": f.name, "mensagem": m })),
                _ => None,
            })
            .collect();
        let origem = if args["perna"].is_null() {
            "valor inicial do programa (5 mm), sem norma nem cálculo por trás: a definir pelo responsável"
        } else {
            "informada no pedido; o programa não dimensiona o filete"
        };
        Ok(json!({ "juntas": ids.len(), "puladas_ja_soldadas": puladas, "perna": perna, "origem_da_perna": origem, "com_problema": falhas, "sem_cordao": sem_cordao }))
    }

    /// Sólidos estruturais que ocupam o mesmo espaço: par a par, depois das caixas envolventes.
    pub(super) fn interferencias(&mut self, args: &Value) -> Result<Value, ErroApi> {
        let doc = self.calcular()?.doc.clone();
        let tolerancia = args["tolerancia"].as_f64().unwrap_or(5.);
        let solidos = solidos_aparados(&doc, &self.cache);
        let previstos = contatos_previstos(&doc, &solidos);
        let mut pares = vec![];
        for (i, a) in solidos.iter().enumerate() {
            for (j, b) in solidos.iter().enumerate().skip(i + 1) {
                if (0..3).any(|k| a.max[k] <= b.min[k] + 1e-6 || b.max[k] <= a.min[k] + 1e-6) || contato_previsto(&solidos, &previstos, i, j) {
                    continue;
                }
                let Ok(c) = a.forma.boolean(&b.forma, fenkra_kernel::Bool::Common) else { continue };
                let v = c.mass().volume;
                if v > tolerancia {
                    let meio: Vec<f64> = c.bbox().map(|(lo, hi)| (0..3).map(|k| r6(((lo[k] + hi[k]) / 2.).round())).collect()).unwrap_or_default();
                    pares.push(json!({ "a": doc.name_of(a.feature), "b": doc.name_of(b.feature), "volume_mm3": v.round(), "onde": meio }));
                }
            }
        }
        Ok(json!({ "solidos": solidos.len(), "interferencias": pares.len(), "tolerancia_mm3": tolerancia, "pares": pares }))
    }

    /// Pórtico, combinações, flecha, verificação do aço e o perfil do catálogo que resolveria.
    pub(super) fn analisar_estrutura(&mut self, args: &Value) -> Result<Value, ErroApi> {
        let doc = self.calcular()?.doc.clone();
        let vars = self.variaveis()?;
        let caso = ler_caso(&doc, &vars, args)?;
        let montagem = caso.montar(&doc).map_err(|m| ErroApi::novo("analise", m))?;
        let res = caso.calcular(&montagem, &doc).map_err(|m| ErroApi::novo("analise", m))?;
        // perfil que resolve, por comando reprovado: o mais leve do catálogo que passa
        let mut sugestoes = vec![];
        let ruins: Vec<Id> = {
            let mut v: Vec<Id> = res.linhas.iter().filter(|l| l.situacao == "não atende").map(|l| l.comando).collect();
            v.dedup();
            v
        };
        for id in &ruins {
            let Some(FeatureKind::StructMember(m)) = doc.feature(*id).map(|f| &f.kind) else { continue };
            let m_kind = m.kind;
            let atual = secao_area(m.kind, &avaliar(&m.dims, &vars));
            let mut candidatos: Vec<(f64, String, String, Vec<f64>)> = crate::biblioteca::perfis()
                .into_iter()
                .filter(|f| f.kind == m.kind)
                .flat_map(|f| {
                    let nome = f.name.clone();
                    f.sizes.into_iter().map(move |(d, dims)| (secao_area(f.kind, &dims), nome.clone(), d, dims))
                })
                .filter(|c| c.0 > atual)
                .collect();
            candidatos.sort_by(|a, b| a.0.total_cmp(&b.0));
            let achado = candidatos.into_iter().find(|c| {
                let mut d = doc.clone();
                if let Some(FeatureKind::StructMember(m)) = d.feature_mut(*id).map(|f| &mut f.kind) {
                    m.dims = c.3.iter().map(|x| x.to_string()).collect();
                }
                // a matriz muda com a seção, mas a peça não é recalculada: troca a seção no modelo já montado
                let Ok(secao) = secao_do_membro(m_kind, &c.3) else { return false };
                let mut outra = montagem.clone();
                for (b, o) in outra.p.barras.iter_mut().zip(&outra.origem) {
                    if o.0 == *id {
                        b.secao = secao;
                    }
                }
                caso.calcular(&outra, &d).is_ok_and(|r| r.linhas.iter().filter(|l| l.comando == *id).all(|l| l.situacao != "não atende"))
            });
            let nome = doc.name_of(*id);
            sugestoes.push(match achado {
                Some(c) => json!({ "membro": nome, "familia": c.1, "designacao": c.2, "cotas": c.3 }),
                None => json!({ "membro": nome, "designacao": null, "motivo": "nenhum perfil da mesma família no catálogo passa sozinho: mude a seção, o vão ou o apoio" }),
            });
        }
        let linhas: Vec<Value> = res
            .linhas
            .iter()
            .map(|l| {
                let mut j = json!({
                    "membro": doc.name_of(l.comando), "barra": l.linha + 1, "perfil": l.perfil, "vao": r6(l.vao),
                    "N": r6(l.n.round()), "M": r6(l.m.round()), "V": r6(l.v.round()), "utilizacao": r6((l.util * 1000.).round() / 1000.),
                    "flecha": r6((l.flecha * 100.).round() / 100.), "flecha_vao_sobre": if l.flecha > 1e-3 && l.vao > 0. { json!((l.vao / l.flecha).round()) } else { Value::Null },
                    "situacao": l.situacao, "avisos": l.avisos,
                });
                if res.combinacoes.len() > 1 {
                    j["combinacao"] = json!(l.combinacao);
                }
                j
            })
            .collect();
        let nao_verificadas = res.linhas.iter().any(|l| l.situacao == "não verificada");
        let mut saida = json!({
            "atende": ruins.is_empty() && !nao_verificadas,
            "unidades": "N, N·mm, mm",
            "combinacao": format!("resistência: {} × permanente + {} × sobrecarga; flecha: cargas sem majoração, limite vão/{}", caso.gg, caso.gq, caso.limite),
            "carga_piso_kN_m2": caso.carga, "permanente_kN_m2": caso.permanente, "fy_MPa": caso.fy, "K": caso.k,
            "barras": linhas,
            "reacoes": res.reacoes,
            "perfil_que_resolve": sugestoes,
            "apoios_adotados": { "como": montagem.como_apoiou, "nos": montagem.adotados.iter().map(|(no, motivo)| json!({ "no": r6v(montagem.p.nos[*no].p), "motivo": motivo })).collect::<Vec<_>>() },
            "aviso": "pré-dimensionamento: quem aprova é o engenheiro",
            "carregados": carregados(&doc, &caso).0,
            "avisos": carregados(&doc, &caso).1,
            "limites": [
                "análise linear de barras: sem segunda ordem, sem flambagem global do pórtico, sem vibração",
                "emenda só pela alma entra articulada; com chapas de mesa, como contínua (a rigidez da ligação não é calculada)",
                "ligações, solda, parafusos, chumbadores e fundação não são verificados aqui",
                "flambagem local só na compressão; na flexão, FLT só no perfil I; sem torção",
                if caso.trav.is_empty() { "não considera vento, impacto, fadiga nem carga no guarda-corpo" } else { "não considera vento, impacto nem fadiga; cargas do guarda-corpo, dos degraus e da plataforma são as informadas no pedido" },
                "não substitui o cálculo nem a responsabilidade de um engenheiro",
            ],
        });
        if res.combinacoes.len() > 1 {
            saida["combinacao"] = json!(format!("envoltória de {} combinações, todas com as cargas variáveis juntas: {} × permanente + {} × variável (sem fator de redução); em `combinacao` de cada barra, a que manda", res.combinacoes.len(), caso.gg, caso.gq));
            saida["combinacoes"] = json!(res.combinacoes);
        }
        if !montagem.deixadas.is_empty() {
            saida["deixadas_de_fora"] = json!({ "membros": montagem.deixadas, "aviso": "sem caminho até um apoio e sem carga: ficaram fora da conta, inclusive o peso próprio delas" });
        }
        if !caso.pedidos().is_empty() {
            saida["ligacoes_por_encosto"] = json!(montagem.p.barras.len() - montagem.origem.len());
            saida["pontas_sem_ligacao"] = json!(montagem.pontas_soltas(&doc, &caso.pedidos()));
        }
        if let Some(a) = args["relatorio"].as_str() {
            let texto = serde_json::to_string_pretty(&saida).map_err(|e| ErroApi::novo("gravacao", e.to_string()))?;
            self.pasta.gravar(a, &["json", "txt"], args["sobrescrever"].as_bool().unwrap_or(false), |p| std::fs::write(p, texto).map_err(|e| ErroApi::novo("gravacao", e.to_string())))?;
        }
        Ok(saida)
    }
}

/// Os campos do pedido de análise: os de `analisar_estrutura`, que `verificar_soldas` também aceita.
fn ler_caso(doc: &Document, vars: &HashMap<String, f64>, args: &Value) -> Result<Caso, ErroApi> {
    let n = |k: &str, p: f64| numero(&args[k], vars, k, p);
    let lista = |k: &str| -> Result<Vec<Id>, ErroApi> { if args[k].is_null() { Ok(vec![]) } else { membros_por_nome(&doc, &nomes(&args[k])) } };
    // carga que a norma não dá: quem não quer aplicar diz 0
    let carga = |k: &str| -> Result<Option<f64>, ErroApi> {
        if args[k].is_null() {
            return Ok(None);
        }
        let v = n(k, 0.)?;
        if v >= 0. {
            Ok(Some(v))
        } else {
            Err(ErroApi::argumento(format!("`{k}` não pode ser negativo")))
        }
    };
    let (trav, degraus) = (lista("travessao_superior")?, lista("degraus")?);
    let (gh, gv, gph, gpv) = (carga("guarda_horizontal")?, carga("guarda_vertical")?, carga("guarda_pontual_horizontal")?, carga("guarda_pontual_vertical")?);
    let (dq, dp) = (carga("degrau_carga")?, carga("degrau_pontual")?);
    let sem_norma = "a NR-12 (Anexo III, itens 5 a e 7 a) exige que resista aos esforços, mas não dá o valor";
    if !args["guarda"].is_null() && trav.is_empty() {
        return Err(ErroApi::argumento("com `guarda`, diga em `travessao_superior` os membros que recebem a carga"));
    }
    if !trav.is_empty() && ((gh.is_none() && gph.is_none()) || (gv.is_none() && gpv.is_none())) {
        return Err(ErroApi::argumento(format!("{sem_norma}: informe a horizontal (`guarda_horizontal` em kN/m ou `guarda_pontual_horizontal` em N) e a vertical (`guarda_vertical` ou `guarda_pontual_vertical`); 0 = não aplicar. Referência: a NR-18, item 18.9.4.2 a, pede 90 kgf/m (0,88 kN/m) na horizontal para periferia de obra, que não é máquina: quem decide o valor é o engenheiro")));
    }
    if trav.is_empty() && [gh, gv, gph, gpv].iter().any(Option::is_some) {
        return Err(ErroApi::argumento("diga em `travessao_superior` os membros que recebem a carga do guarda-corpo"));
    }
    if !degraus.is_empty() && dq.is_none() && dp.is_none() {
        return Err(ErroApi::argumento(format!("{sem_norma}: informe `degrau_carga` (kN/m em cada degrau) ou `degrau_pontual` (N no meio de um degrau por vez); 0 = não aplicar")));
    }
    if degraus.is_empty() && (dq.is_some() || dp.is_some()) {
        return Err(ErroApi::argumento("diga em `degraus` os membros que são degraus"));
    }
    let plataforma = carga("plataforma_horizontal")?.unwrap_or(0.);
    let caso = Caso {
        escada: lista("escada")?,
        guarda: lista("guarda")?,
        trav,
        degraus,
        gh: gh.unwrap_or(0.),
        gv: gv.unwrap_or(0.),
        gph: gph.unwrap_or(0.),
        gpv: gpv.unwrap_or(0.),
        dq: dq.unwrap_or(0.),
        dp: dp.unwrap_or(0.),
        plataforma,
        deixar_soltas: args["deixar_soltas"].as_bool().unwrap_or(false),
        fy: n("fy", 250.)?,
        k: n("k", 1.)?,
        gg: n("gama_g", 1.25)?,
        gq: n("gama_q", 1.5)?,
        limite: n("flecha_limite", 350.)?,
        carga: n("carga_piso", vars.get("carga_piso").copied().unwrap_or(0.))?,
        permanente: n("permanente", 0.)?,
        piso: if args["piso"].is_null() { vec![] } else { membros_por_nome(&doc, &nomes(&args["piso"]))? },
        fora: if args["fora"].is_null() { vec![] } else { membros_por_nome(&doc, &nomes(&args["fora"]))? },
        apoios: match args["apoios"].as_array() {
            Some(l) => l.iter().map(|a| apoio(a, vars)).collect::<Result<_, _>>()?,
            None => vec![],
        },
    };
    if (caso.carga > 0. || caso.plataforma > 0.) && caso.piso.is_empty() {
        return Err(ErroApi::argumento("informe em `piso` os membros que recebem a carga do piso"));
    }
    Ok(caso)
}

/// Um caso de carga resolvido, já majorado: nome, pórtico, (comando, linha) das barras e resultado.
pub(super) type CasoResolvido = (String, Portico, Vec<(Id, usize)>, Resultado);

/// Campos da análise que fazem `verificar_soldas` usar a envoltória dela.
pub(super) const CAMPOS_DA_ANALISE: [&str; 21] = ["piso", "carga_piso", "permanente", "fora", "escada", "guarda", "travessao_superior", "degraus", "guarda_horizontal", "guarda_vertical", "guarda_pontual_horizontal", "guarda_pontual_vertical", "degrau_carga", "degrau_pontual", "plataforma_horizontal", "deixar_soltas", "gama_g", "gama_q", "k", "flecha_limite", "perfil_fora"];

/// Os membros que cada carga recebeu, por nome, e o aviso de quem não parece travessão.
fn carregados(doc: &Document, caso: &Caso) -> (Value, Vec<String>) {
    let nomes = |v: &[Id]| v.iter().map(|id| doc.name_of(*id)).collect::<Vec<_>>();
    let estranhos: Vec<String> = nomes(&caso.trav).into_iter().filter(|n| {
        let n = n.to_lowercase();
        !n.contains("travess") && !n.contains("corrim")
    }).collect();
    let mut avisos = vec![];
    if !estranhos.is_empty() {
        avisos.push(format!("`travessao_superior` deu a carga do guarda-corpo também a quem não parece travessão: {}. O nome casa pelo começo: escreva o nome inteiro do travessão", estranhos.join(", ")));
    }
    (json!({ "piso": nomes(&caso.piso), "travessao_superior": nomes(&caso.trav), "degraus": nomes(&caso.degraus) }), avisos)
}

/// As combinações de `analisar_estrutura`, resolvidas (majoradas), os comandos deixados fora e o resumo
/// de quem recebeu carga.
pub(super) fn casos_para_solda(doc: &Document, vars: &HashMap<String, f64>, args: &Value) -> Result<(Vec<CasoResolvido>, Vec<Id>, Value, Vec<String>), ErroApi> {
    let caso = ler_caso(doc, vars, args)?;
    let mont = caso.montar(doc).map_err(|m| ErroApi::novo("analise", m))?;
    let nome = |b: usize| mont.origem.get(b).map(|o| nome_da_linha(doc, *o)).unwrap_or_else(|| "ligação por encosto".into());
    let sistema = Sistema::montar(&mont.p).map_err(|f| ErroApi::novo("analise", f.texto(&mont.p, nome)))?;
    let mut casos = vec![];
    for (n, elu, _) in caso.combinacoes(doc, &mont) {
        let r = sistema.resolver(&elu.nos, &elu.q).map_err(|m| ErroApi::novo("analise", m))?;
        let mut p = mont.p.clone();
        p.barras.iter_mut().zip(&elu.q).for_each(|(b, q)| b.q = *q);
        p.nos.iter_mut().zip(&elu.nos).for_each(|(no, f)| no.carga = *f);
        casos.push((n, p, mont.origem.clone(), r));
    }
    let (quem, avisos) = carregados(doc, &caso);
    Ok((casos, caso.fora.clone(), quem, avisos))
}

/// Leva o sólido do referencial local do membro (X, Y, Z = X, Y, eixo) para o mundo.
fn no_mundo(forma: &fenkra_kernel::Shape, q: &fenkra_kernel::Frame) -> Option<fenkra_kernel::Shape> {
    use fenkra_kernel::Xform;
    let m = [q.x, q.y(), q.normal];
    // matriz com os eixos nas colunas: r[linha][coluna] = m[coluna][linha]
    let r = |l: usize, c: usize| m[c][l];
    let angulo = ((r(0, 0) + r(1, 1) + r(2, 2) - 1.) / 2.).clamp(-1., 1.).acos();
    let girada = if angulo < 1e-9 {
        forma.clone()
    } else {
        let eixo = if (std::f64::consts::PI - angulo).abs() < 1e-6 {
            let c = (0..3).max_by(|i, j| r(*i, *i).total_cmp(&r(*j, *j)))?;
            [r(0, c) + f64::from(c == 0), r(1, c) + f64::from(c == 1), r(2, c) + f64::from(c == 2)]
        } else {
            [r(2, 1) - r(1, 2), r(0, 2) - r(2, 0), r(1, 0) - r(0, 1)]
        };
        let n = norma(eixo);
        forma.transformed(Xform::Rotate([0.; 3], [eixo[0] / n, eixo[1] / n, eixo[2] / n], angulo.to_degrees())).ok()?
    };
    girada.transformed(Xform::Translate(q.origin)).ok()
}

const ARTICULADO: [bool; 6] = [true, true, true, false, false, false];

/// `[x, y, z]` (articulado) ou `{"em": [x, y, z], "preso": [ux, uy, uz, rx, ry, rz]}`.
fn apoio(v: &Value, vars: &HashMap<String, f64>) -> Result<(V3, [bool; 6]), ErroApi> {
    if v.is_array() {
        return Ok((ponto(v, vars, "apoios")?, ARTICULADO));
    }
    let mut g = ARTICULADO;
    if let Some(l) = v["preso"].as_array() {
        for (i, x) in l.iter().take(6).enumerate() {
            g[i] = x.as_bool().unwrap_or(x.as_f64() == Some(1.));
        }
    }
    Ok((ponto(&v["em"], vars, "apoios")?, g))
}

fn avaliar(dims: &[String], vars: &HashMap<String, f64>) -> Vec<f64> {
    dims.iter().map(|d| eval_str(d.trim(), vars).unwrap_or(0.)).collect()
}

fn secao_area(k: SectionKind, d: &[f64]) -> f64 {
    fenkra_solidos::st_portico::secao_do_membro(k, d).map(|s| s.area).unwrap_or(0.)
}

struct Caso {
    fy: f64,
    k: f64,
    gg: f64,
    gq: f64,
    limite: f64,
    /// sobrecarga e permanente do piso, kN/m² (= 0,001 N/mm²)
    carga: f64,
    permanente: f64,
    piso: Vec<Id>,
    fora: Vec<Id>,
    /// ponto e graus presos; vazio = os pés de pilar e de escada
    apoios: Vec<(V3, [bool; 6])>,
    /// comandos da escada e do guarda-corpo: ligam-se ao resto onde encostam
    escada: Vec<Id>,
    guarda: Vec<Id>,
    trav: Vec<Id>,
    degraus: Vec<Id>,
    /// carga no travessão superior: distribuída (kN/m = N/mm) e concentrada (N)
    gh: f64,
    gv: f64,
    gph: f64,
    gpv: f64,
    /// carga em cada degrau (kN/m) e concentrada num degrau por vez (N)
    dq: f64,
    dp: f64,
    /// força horizontal total na plataforma (N)
    plataforma: f64,
    deixar_soltas: bool,
}

/// O modelo pronto para receber as combinações: a peça só é recalculada aqui, uma vez.
#[derive(Clone)]
struct Montagem {
    p: Portico,
    /// (comando, linha) das primeiras barras; as demais são ligações por encosto
    origem: Vec<(Id, usize)>,
    trib: HashMap<(Id, usize), f64>,
    como_apoiou: &'static str,
    adotados: Vec<(usize, String)>,
    deixadas: Vec<String>,
}

fn nome_da_linha(doc: &Document, o: (Id, usize)) -> String {
    format!("{} (linha {})", doc.name_of(o.0), o.1 + 1)
}

impl Montagem {
    /// Pontas dos comandos pedidos que não se ligam a nada nem se apoiam.
    fn pontas_soltas(&self, doc: &Document, pedidos: &[Id]) -> Vec<Value> {
        let mut soltas: BTreeMap<String, usize> = BTreeMap::new();
        for (b, o) in self.p.barras.iter().zip(&self.origem) {
            for no in [b.i, b.j] {
                if pedidos.contains(&o.0) && !self.p.nos[no].apoio.iter().any(|a| *a) && self.p.barras.iter().filter(|x| x.i == no || x.j == no).count() == 1 {
                    *soltas.entry(doc.name_of(o.0)).or_default() += 1;
                }
            }
        }
        soltas.into_iter().map(|(membro, pontas)| json!({ "membro": membro, "pontas": pontas })).collect()
    }
}

/// Cargas de uma combinação: nos nós e distribuída nas barras.
#[derive(Clone)]
struct Cargas {
    nos: Vec<[f64; 6]>,
    q: Vec<V3>,
}

struct LinhaRes {
    comando: Id,
    linha: usize,
    perfil: String,
    vao: f64,
    n: f64,
    m: f64,
    v: f64,
    util: f64,
    flecha: f64,
    situacao: &'static str,
    avisos: Vec<String>,
    /// combinação que manda
    combinacao: String,
}

struct Saida {
    linhas: Vec<LinhaRes>,
    reacoes: Vec<Value>,
    /// resumo de cada combinação, com o equilíbrio (soma das cargas e das reações)
    combinacoes: Vec<Value>,
}

impl Caso {
    /// Largura de influência de cada linha de piso (mm): meia distância até as vizinhas paralelas.
    fn influencia(&self, doc: &Document) -> HashMap<(Id, usize), f64> {
        let linhas: Vec<(Id, fenkra_solidos::st_frames::MemberFrame)> = self.piso.iter().flat_map(|id| fenkra_solidos::st_frames::member_frames(doc, *id).into_iter().map(move |f| (*id, f))).collect();
        linhas
            .iter()
            .map(|(id, f)| {
                let lado = [-f.z[1], f.z[0], 0.];
                let pos = |g: &fenkra_solidos::st_frames::MemberFrame| dot(g.start, lado);
                let eu = pos(f);
                let paralelas = linhas.iter().filter(|(_, g)| dot(g.z, f.z).abs() > 0.999);
                let (mut antes, mut depois) = (0f64, 0f64);
                for (_, g) in paralelas {
                    let d = pos(g) - eu;
                    if d < -1. && (antes == 0. || -d < antes) {
                        antes = -d;
                    }
                    if d > 1. && (depois == 0. || d < depois) {
                        depois = d;
                    }
                }
                ((*id, f.line), (antes + depois) / 2.)
            })
            .collect()
    }

    /// Comandos que se ligam ao resto por encosto.
    fn pedidos(&self) -> Vec<Id> {
        [&self.escada, &self.guarda, &self.trav, &self.degraus].into_iter().flatten().copied().collect()
    }

    /// Modelo de barras com apoios, ligações e o que fica de fora.
    fn montar(&self, doc: &Document) -> Result<Montagem, String> {
        let mut sem = doc.clone();
        for f in &mut sem.features {
            if self.fora.contains(&f.id) {
                f.suppressed = true;
            }
        }
        // nós no meio de quem recebe carga concentrada: é a pior posição entre dois apoios
        let mut meios: Vec<Id> = vec![];
        if self.gph > 0. || self.gpv > 0. {
            meios.extend(&self.trav);
        }
        if self.dp > 0. {
            meios.extend(&self.degraus);
        }
        let guarda: Vec<Id> = self.guarda.iter().chain(&self.trav).copied().collect();
        let mb = modelo_das_barras(&sem, &self.pedidos(), &meios, &guarda)?;
        let (mut p, mut origem) = (mb.portico, mb.origem);
        let mut usado = vec![false; p.nos.len()];
        for b in &p.barras {
            (usado[b.i], usado[b.j]) = (true, true);
        }
        let mut adotados: Vec<(usize, String)> = vec![];
        let como_apoiou = if !self.apoios.is_empty() {
            for (k, n) in p.nos.iter_mut().enumerate() {
                if let Some((_, g)) = self.apoios.iter().find(|(a, _)| norma(sub(*a, n.p)) < 1.) {
                    n.apoio = *g;
                    adotados.push((k, "dado no pedido".into()));
                }
            }
            "os apoios dados no pedido"
        } else if !mb.pes.is_empty() {
            for (no, id, motivo) in &mb.pes {
                p.nos[*no].apoio = ARTICULADO;
                adotados.push((*no, format!("{motivo}: {}", doc.name_of(*id))));
            }
            "automático: placa de base, pé de pilar e pé de escada, articulados"
        } else {
            let chao = p.nos.iter().zip(&usado).filter(|x| *x.1).map(|x| x.0.p[2]).fold(f64::MAX, f64::min);
            for (k, n) in p.nos.iter_mut().enumerate() {
                if usado[k] && n.p[2] < chao + 1. {
                    n.apoio = ARTICULADO;
                    adotados.push((k, "nó mais baixo".into()));
                }
            }
            "automático: não há pé de pilar nem de escada, então os nós mais baixos, articulados"
        };
        // pontas articuladas guardadas na peça e emendas só pela alma (B631)
        fenkra_solidos::st_portico_doc::articular(&sem, &mut p, &origem);
        let trib = self.influencia(&sem);
        let mut deixadas: Vec<String> = vec![];
        if self.deixar_soltas {
            let carregada = |o: &(Id, usize)| {
                (trib.get(o).is_some_and(|l| *l > 0.) && (self.carga > 0. || self.permanente > 0.))
                    || (self.plataforma > 0. && self.piso.contains(&o.0))
                    || self.trav.contains(&o.0)
                    || self.degraus.contains(&o.0)
            };
            let mut tirar = vec![false; p.barras.len()];
            for g in grupos_sem_apoio(&p) {
                if g.iter().any(|&b| origem.get(b).is_some_and(|o| carregada(o))) {
                    continue;
                }
                for b in g {
                    tirar[b] = true;
                    if let Some(o) = origem.get(b) {
                        let nome = nome_da_linha(doc, *o);
                        if !deixadas.contains(&nome) {
                            deixadas.push(nome);
                        }
                    }
                }
            }
            let mut k = 0;
            origem.retain(|_| {
                k += 1;
                !tirar[k - 1]
            });
            let mut k = 0;
            p.barras.retain(|_| {
                k += 1;
                !tirar[k - 1]
            });
            adotados.retain(|(no, _)| p.barras.iter().any(|b| b.i == *no || b.j == *no));
        }
        Ok(Montagem { p, origem, trib, como_apoiou, adotados, deixadas })
    }

    /// As combinações: a primeira é permanente + sobrecarga; cada uma das outras soma a ela uma carga
    /// horizontal ou concentrada. Cada uma sai majorada e sem majorar.
    fn combinacoes(&self, doc: &Document, m: &Montagem) -> Vec<(String, Cargas, Cargas)> {
        let p = &m.p;
        let mut elu = Cargas { nos: vec![[0.; 6]; p.nos.len()], q: vec![[0.; 3]; p.barras.len()] };
        let mut els = elu.clone();
        for (k, (b, o)) in p.barras.iter().zip(&m.origem).enumerate() {
            let material = match doc.feature(o.0).map(|f| &f.kind) {
                Some(FeatureKind::StructMember(x)) if !x.material.trim().is_empty() => x.material.clone(),
                _ => doc.props.material.clone(),
            };
            let proprio = b.secao.area * fenkra_core::materiais::densidade(&material) * 1e-6 * fenkra_solidos::st_portico_doc::G;
            let l = m.trib.get(o).copied().unwrap_or(0.);
            let permanente = proprio + self.permanente * 1e-3 * l;
            let variavel = self.carga * 1e-3 * l + if self.degraus.contains(&o.0) { self.dq } else { 0. };
            elu.q[k] = [0., 0., -(self.gg * permanente + self.gq * variavel)];
            els.q[k] = [0., 0., -(permanente + variavel)];
        }
        // soma à primeira uma carga variável: distribuída (barra, q) e nos nós (nó, força)
        let com = |nome: String, dist: &[(usize, V3)], pontos: &[(usize, V3)]| {
            let (mut a, mut b) = (elu.clone(), els.clone());
            for (c, fator) in [(&mut a, self.gq), (&mut b, 1.)] {
                for &(k, v) in dist {
                    c.q[k] = soma(c.q[k], v, fator);
                }
                for &(no, v) in pontos {
                    for d in 0..3 {
                        c.nos[no][d] += fator * v[d];
                    }
                }
            }
            (nome, a, b)
        };
        let mut out = vec![("permanente + sobrecarga".to_string(), elu.clone(), els.clone())];
        // linhas de um grupo de comandos, com as barras de cada uma na ordem
        let linhas_de = |ids: &[Id]| {
            let mut v: Vec<((Id, usize), Vec<usize>)> = vec![];
            for (k, o) in m.origem.iter().enumerate().filter(|x| ids.contains(&x.1 .0)) {
                match v.iter_mut().find(|x| x.0 == *o) {
                    Some(x) => x.1.push(k),
                    None => v.push((*o, vec![k])),
                }
            }
            v
        };
        let meio_de = |barras: &[usize]| soma(soma([0.; 3], p.nos[p.barras[barras[0]].i].p, 0.5), p.nos[p.barras[barras[barras.len() - 1]].j].p, 0.5);
        let trilhos = linhas_de(&self.trav);
        let centro = trilhos.iter().fold([0.; 3], |c, l| soma(c, meio_de(&l.1), 1. / trilhos.len() as f64));
        for (o, barras) in &trilhos {
            let d = sub(p.nos[p.barras[barras[barras.len() - 1]].j].p, p.nos[p.barras[barras[0]].i].p);
            let l = d[0].hypot(d[1]);
            if l < 1e-6 {
                continue;
            }
            let mut n = [d[1] / l, -d[0] / l, 0.];
            // "para fora" é o lado oposto ao meio de todos os travessões
            let lado = dot(sub(meio_de(barras), centro), n);
            let rotulos = if lado.abs() > 1. {
                if lado < 0. {
                    n = [-n[0], -n[1], 0.];
                }
                ["para fora".to_string(), "para dentro".to_string()]
            } else {
                let dir = format!("({:.2}; {:.2})", n[0], n[1]);
                [format!("no sentido {dir}"), format!("no sentido contrário a {dir}")]
            };
            for (s, rotulo) in [1., -1.].into_iter().zip(rotulos) {
                if self.gh > 0. || self.gv > 0. {
                    let q = [s * self.gh * n[0], s * self.gh * n[1], -self.gv];
                    out.push(com(format!("guarda-corpo distribuída {rotulo}: {}", nome_da_linha(doc, *o)), &barras.iter().map(|b| (*b, q)).collect::<Vec<_>>(), &[]));
                }
                if self.gph > 0. || self.gpv > 0. {
                    let mut nos: Vec<usize> = barras.iter().flat_map(|b| [p.barras[*b].i, p.barras[*b].j]).collect();
                    nos.sort_unstable();
                    nos.dedup();
                    for no in nos {
                        let f = [s * self.gph * n[0], s * self.gph * n[1], -self.gpv];
                        let q = p.nos[no].p;
                        out.push(com(format!("guarda-corpo concentrada {rotulo} em ({:.0}, {:.0}, {:.0}): {}", q[0], q[1], q[2], nome_da_linha(doc, *o)), &[], &[(no, f)]));
                    }
                }
            }
        }
        if self.dp > 0. {
            for (o, barras) in linhas_de(&self.degraus) {
                let meio = meio_de(&barras);
                let no = barras.iter().flat_map(|b| [p.barras[*b].i, p.barras[*b].j]).min_by(|a, b| norma(sub(p.nos[*a].p, meio)).total_cmp(&norma(sub(p.nos[*b].p, meio))));
                if let Some(no) = no {
                    out.push(com(format!("degrau com carga concentrada: {}", nome_da_linha(doc, o)), &[], &[(no, [0., 0., -self.dp])]));
                }
            }
        }
        if self.plataforma > 0. {
            let piso: Vec<usize> = linhas_de(&self.piso).into_iter().flat_map(|x| x.1).collect();
            let total: f64 = piso.iter().map(|k| norma(sub(p.nos[p.barras[*k].j].p, p.nos[p.barras[*k].i].p))).sum();
            if total > 0. {
                let w = self.plataforma / total;
                for (nome, v) in [("+X", [w, 0., 0.]), ("-X", [-w, 0., 0.]), ("+Y", [0., w, 0.]), ("-Y", [0., -w, 0.])] {
                    out.push(com(format!("horizontal na plataforma {nome}"), &piso.iter().map(|k| (*k, v)).collect::<Vec<_>>(), &[]));
                }
            }
        }
        out
    }

    /// Resolve todas as combinações com a matriz fatorada uma vez e devolve a envoltória por barra.
    fn calcular(&self, mont: &Montagem, doc: &Document) -> Result<Saida, String> {
        let (p, origem) = (&mont.p, &mont.origem);
        let nome_da_barra = |b: usize| origem.get(b).map(|o| nome_da_linha(doc, *o)).unwrap_or_else(|| "ligação por encosto".into());
        let sistema = Sistema::montar(p).map_err(|f| f.texto(p, nome_da_barra))?;
        // seção de aço de cada barra; a que não se verifica leva uma de enchimento e o motivo
        let mut secoes = vec![];
        let mut sem_verificar: Vec<Option<String>> = vec![];
        for o in origem {
            match fenkra_solidos::st_portico_doc::secoes_aco(doc, &[*o], self.fy) {
                Ok(v) => {
                    secoes.extend(v);
                    sem_verificar.push(None);
                }
                Err(m) => {
                    secoes.push(va::tubo_redondo(10., 1., fenkra_solidos::st_portico::E_ACO, self.fy));
                    sem_verificar.push(Some(m));
                }
            }
        }
        // linhas unidas por emenda são uma viga só: a flecha é medida de apoio a apoio, senão o
        // que a emenda desce some na corda de cada metade
        let mut junto: HashMap<(u64, usize), (u64, usize)> = HashMap::new();
        for (a, b, _) in fenkra_solidos::st_portico_doc::emendas(doc) {
            let raiz = |j: &HashMap<(u64, usize), (u64, usize)>, mut k: (u64, usize)| {
                while let Some(&x) = j.get(&k) {
                    k = x;
                }
                k
            };
            let (ra, rb) = (raiz(&junto, (a.0 .0 .0, a.0 .1)), raiz(&junto, (b.0 .0 .0, b.0 .1)));
            if ra != rb {
                junto.insert(ra.max(rb), ra.min(rb));
            }
        }
        let mut por_linha: BTreeMap<(u64, usize), Vec<usize>> = BTreeMap::new();
        for (i, o) in origem.iter().enumerate() {
            let mut k = (o.0 .0, o.1);
            while let Some(&x) = junto.get(&k) {
                k = x;
            }
            por_linha.entry(k).or_default().push(i);
        }
        let mut envoltoria: Vec<LinhaRes> = vec![];
        let mut pior_de: Vec<f64> = vec![];
        let mut resumo = vec![];
        let mut reacoes: Vec<(usize, [f64; 3], [f64; 3], [f64; 3])> = vec![];
        for (nome, c_elu, c_els) in self.combinacoes(doc, mont) {
            let ru: Resultado = sistema.resolver(&c_elu.nos, &c_elu.q)?;
            let rs: Resultado = sistema.resolver(&c_els.nos, &c_els.q)?;
            let mut elu = p.clone();
            for (b, q) in elu.barras.iter_mut().zip(&c_elu.q) {
                b.q = *q;
            }
            let ver = va::verificar(&elu, &ru, &secoes, self.fy, self.k);
            // deslocamento transversal global no ponto x de cada barra, na combinação sem majoração
            let desloc = |i: usize, e: &fenkra_solidos::st_portico::Esforcos| -> V3 {
                let ex = rs.barras[i].eixos;
                soma(soma([0.; 3], ex[1], e.v), ex[2], e.w)
            };
            let (mut m_max, mut util_max) = (0f64, 0f64);
            for (li, (&(id, linha), barras)) in por_linha.iter().enumerate() {
                let id = Id(id);
                let primeira = barras[0];
                let vao: f64 = barras.iter().map(|i| rs.barras[*i].comprimento).sum();
                let horizontal = rs.barras[primeira].eixos[0][2].abs() < 0.3;
                let mut flecha = 0f64;
                if horizontal {
                    // cada ponto do diagrama na sua posição ao longo da viga; a corda liga os dois extremos
                    let u = rs.barras[primeira].eixos[0];
                    let mut pontos: Vec<(f64, V3)> = vec![];
                    for &i in barras {
                        let origem_da_barra = p.nos[p.barras[i].i].p;
                        let x = rs.barras[i].eixos[0];
                        for e in &rs.barras[i].diagrama {
                            // o deslocamento da barra é o dos nós mais o da linha elástica
                            pontos.push((dot(soma(origem_da_barra, x, e.x), u), desloc(i, e)));
                        }
                    }
                    pontos.sort_by(|a, b| a.0.total_cmp(&b.0));
                    if let (Some(&(s0, ini)), Some(&(s1, fim))) = (pontos.first(), pontos.last()) {
                        for &(x, d) in &pontos {
                            let t = if s1 > s0 { (x - s0) / (s1 - s0) } else { 0. };
                            flecha = flecha.max(norma(sub(d, soma(ini, sub(fim, ini), t))));
                        }
                    }
                }
                let motivo = barras.iter().find_map(|i| sem_verificar[*i].clone());
                let da_linha = |f: &dyn Fn(&va::Verificacao) -> f64| barras.iter().filter_map(|i| ver.iter().find(|v| v.barra == *i)).map(f).fold(0., f64::max);
                let esforco = |f: &dyn Fn(&fenkra_solidos::st_portico::Esforcos) -> f64| barras.iter().map(|i| ru.barras[*i].maximo(f)).fold(0., f64::max);
                let (n, mf, v, util) = match motivo {
                    None => (da_linha(&|v| v.n_sd), da_linha(&|v| v.my_sd.max(v.mz_sd)), da_linha(&|v| v.v_sd), da_linha(&|v| v.utilizacao)),
                    Some(_) => (esforco(&|e| e.n), esforco(&|e| e.my).max(esforco(&|e| e.mz)), esforco(&|e| e.vy).max(esforco(&|e| e.vz)), 0.),
                };
                let uso_flecha = if horizontal && vao > 0. { flecha / (vao / self.limite) } else { 0. };
                let pior = util.max(uso_flecha);
                (m_max, util_max) = (m_max.max(mf), util_max.max(util));
                let mut avisos: Vec<String> = match &motivo {
                    Some(t) => vec![format!("resistência não verificada: {t}")],
                    None => barras.iter().flat_map(|i| ver.iter().filter(move |v| v.barra == *i).flat_map(|v| v.avisos.clone())).collect(),
                };
                avisos.dedup();
                if li == envoltoria.len() {
                    let perfil = match doc.feature(id).map(|f| &f.kind) {
                        Some(FeatureKind::StructMember(x)) if !x.designation.is_empty() => format!("{} {}", x.family, x.designation),
                        Some(FeatureKind::StructMember(x)) => kind_label(x.kind).to_string(),
                        _ => String::new(),
                    };
                    envoltoria.push(LinhaRes { comando: id, linha, perfil, vao, n, m: mf, v, util, flecha, situacao: "atende", avisos, combinacao: nome.clone() });
                    pior_de.push(pior);
                } else {
                    let e = &mut envoltoria[li];
                    (e.n, e.m, e.v) = (e.n.max(n), e.m.max(mf), e.v.max(v));
                    (e.util, e.flecha) = (e.util.max(util), e.flecha.max(flecha));
                    for a in avisos {
                        if !e.avisos.contains(&a) {
                            e.avisos.push(a);
                        }
                    }
                    if pior > pior_de[li] {
                        pior_de[li] = pior;
                        e.combinacao = nome.clone();
                    }
                }
                let pior = pior_de[li];
                envoltoria[li].situacao = if pior > 1. { "não atende" } else if motivo.is_some() { "não verificada" } else if pior > 0.9 { "no limite" } else { "atende" };
            }
            let mut carga = [0.; 3];
            for (b, q) in p.barras.iter().zip(&c_elu.q) {
                carga = soma(carga, *q, norma(sub(p.nos[b.j].p, p.nos[b.i].p)));
            }
            for f in &c_elu.nos {
                carga = soma(carga, [f[0], f[1], f[2]], 1.);
            }
            let soma_reacoes = ru.reacoes.iter().fold([0.; 3], |a, x| soma(a, [x[0], x[1], x[2]], 1.));
            resumo.push(json!({ "nome": nome, "carga_majorada_N": r6v(carga.map(f64::round)), "reacao_majorada_N": r6v(soma_reacoes.map(f64::round)), "M_max": r6(m_max.round()), "utilizacao_max": r6((util_max * 1000.).round() / 1000.) }));
            let tres = |r: [f64; 6]| [r[0], r[1], r[2]];
            let apoiados = p.nos.iter().enumerate().filter(|(k, n)| n.apoio.iter().any(|a| *a) && p.barras.iter().any(|b| b.i == *k || b.j == *k));
            for (i, (k, _)) in apoiados.enumerate() {
                let maior = tres(ru.reacoes[k]).map(f64::abs);
                if i == reacoes.len() {
                    reacoes.push((k, tres(rs.reacoes[k]), tres(ru.reacoes[k]), maior));
                } else {
                    reacoes[i].3 = [0, 1, 2].map(|d| reacoes[i].3[d].max(maior[d]));
                }
            }
        }
        let varias = resumo.len() > 1;
        let reacoes = reacoes
            .into_iter()
            .map(|(k, rs, ru, maior)| {
                let mut j = json!({ "no": r6v(p.nos[k].p), "caracteristica_N": r6v(rs.map(f64::round)), "majorada_N": r6v(ru.map(f64::round)) });
                if varias {
                    j["maior_majorada_N"] = json!(r6v(maior.map(f64::round)));
                }
                j
            })
            .collect();
        Ok(Saida { linhas: envoltoria, reacoes, combinacoes: resumo })
    }
}

/// O comando de membro `id` recalculado sem os outros itens estruturais; `None` quando nada corta nem
/// fura depois dele.
fn so_com_os_cortes(doc: &Document, id: Id) -> Option<fenkra_kernel::Shape> {
    let k = doc.features.iter().position(|f| f.id == id)?;
    let corta = |f: &fenkra_core::Feature| !f.suppressed && (matches!(&f.kind, FeatureKind::Extrude(e) if e.op == fenkra_core::BoolOp::Cut) || matches!(f.kind, FeatureKind::Hole(_)));
    if !matches!(doc.features[k].kind, FeatureKind::StructMember(_)) || !doc.features[k + 1..].iter().any(corta) {
        return None;
    }
    let mut so = doc.clone();
    for f in &mut so.features {
        if f.id != id && matches!(f.kind, FeatureKind::StructMember(_) | FeatureKind::StructPlate(_) | FeatureKind::StructGusset(_) | FeatureKind::StructWeld(_) | FeatureKind::StructLigacao(_)) {
            f.suppressed = true;
        }
    }
    fenkra_solidos::final_shape(&so)
}

/// Sólido estrutural no mundo, já com os cortes e furos.
struct Aparado {
    feature: Id,
    trecho: usize,
    kind: fenkra_solidos::StructItem,
    forma: fenkra_kernel::Shape,
    min: V3,
    max: V3,
}

/// Algum corte ou furo posterior ao comando `id` chega na caixa? Sem a ferramenta guardada, responde
/// que sim.
fn corte_alcanca(doc: &Document, cache: &fenkra_solidos::Cache, id: Id, min: V3, max: V3) -> bool {
    let Some(k) = doc.features.iter().position(|f| f.id == id) else { return false };
    doc.features[k + 1..]
        .iter()
        .filter(|f| !f.suppressed && (matches!(&f.kind, FeatureKind::Extrude(e) if e.op == fenkra_core::BoolOp::Cut) || matches!(f.kind, FeatureKind::Hole(_))))
        .any(|f| cache.caixa_da_ferramenta(f.id).is_none_or(|(a, b)| (0..3).all(|i| a[i] <= max[i] + 0.1 && b[i] >= min[i] - 0.1)))
}

/// Um sólido por trecho, placa, cordão e fixador, no mundo, com a caixa envolvente.
fn solidos_aparados(doc: &Document, cache: &fenkra_solidos::Cache) -> Vec<Aparado> {
    // os sólidos por trecho vêm sem os cortes feitos depois: cada comando cortado é refeito sozinho
    // (só ele e os cortes) e o trecho fica com a parte que sobra nele
    let mut cortados: HashMap<Id, Option<fenkra_kernel::Shape>> = HashMap::new();
    fenkra_solidos::structural_members(doc)
        .iter()
        .filter_map(|m| {
            let mut forma = no_mundo(&m.shape, &m.frame)?;
            let (a, b) = forma.bbox()?;
            // refazer o comando com os cortes é caro: só para o trecho que um corte alcança
            if corte_alcanca(doc, cache, m.feature, a, b) {
                if let Some(c) = cortados.entry(m.feature).or_insert_with(|| so_com_os_cortes(doc, m.feature)) {
                    forma = forma.boolean(c, fenkra_kernel::Bool::Common).ok()?;
                }
            }
            let (min, max) = forma.bbox()?;
            Some(Aparado { feature: m.feature, trecho: m.index, kind: m.kind, forma, min, max })
        })
        .collect()
}

/// Para cada sólido, os que ele pode tocar sem ser interferência: o fixador de uma ligação com as peças
/// dela e os trechos que ela fura; o cordão com o que ele une. Todo o resto conta.
fn contatos_previstos(doc: &Document, solidos: &[Aparado]) -> Vec<std::collections::HashSet<usize>> {
    use fenkra_solidos::StructItem::{Fixador, Weld};
    let peca = |s: &Aparado| !matches!(s.kind, Weld | Fixador);
    solidos
        .iter()
        .map(|s| {
            if peca(s) {
                return Default::default();
            }
            let feature = doc.feature(s.feature).map(|f| &f.kind);
            // as faces escolhidas do cordão: a peça que passa por um desses pontos é unida por ele
            let faces: &[V3] = match feature {
                Some(FeatureKind::StructWeld(w)) if s.kind == Weld => &w.faces,
                _ => &[],
            };
            solidos
                .iter()
                .enumerate()
                .filter(|(_, o)| {
                    if let Some(FeatureKind::StructLigacao(l)) = feature {
                        let furado = [Some(l.a), l.b.filter(|_| l.tipo.precisa_de_dois())].into_iter().flatten().any(|r| r.membro == o.feature && r.trecho as usize == o.trecho);
                        return o.feature == s.feature || (o.kind != Weld && o.kind != Fixador && furado);
                    }
                    peca(o) && faces.iter().any(|p| (0..3).all(|k| p[k] > o.min[k] - 0.5 && p[k] < o.max[k] + 0.5) && o.forma.signed_distances(&[*p]).is_ok_and(|d| d.first().is_some_and(|d| d.abs() < 0.5)))
                })
                .map(|(i, _)| i)
                .collect()
        })
        .collect()
}

/// Verdadeiro quando o volume comum entre os dois é o esperado da própria união.
fn contato_previsto(solidos: &[Aparado], previstos: &[std::collections::HashSet<usize>], i: usize, j: usize) -> bool {
    let cordao = |k: usize| solidos[k].kind == fenkra_solidos::StructItem::Weld;
    // dois cordões que unem uma mesma peça se encontram no canto
    previstos[i].contains(&j) || previstos[j].contains(&i) || (cordao(i) && cordao(j) && !previstos[i].is_disjoint(&previstos[j]))
}

/// Onde está cada trecho: serve para conferir que toda barra prevista existe e toca o que deve.
pub(super) fn caixas_dos_membros(doc: &Document, cache: &fenkra_solidos::Cache) -> Vec<Value> {
    let barras: std::collections::HashSet<Id> = doc.features.iter().filter(|f| matches!(f.kind, FeatureKind::StructMember(_))).map(|f| f.id).collect();
    solidos_aparados(doc, cache).into_iter().filter(|s| barras.contains(&s.feature)).map(|s| json!({ "nome": doc.name_of(s.feature), "min": s.min.map(r6), "max": s.max.map(r6) })).collect()
}
