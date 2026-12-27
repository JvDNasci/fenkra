// SPDX-License-Identifier: LGPL-2.1-or-later
//! A sessão de trabalho: uma peça aberta e a lista fechada de comandos sobre ela.

use crate::checador::{self, Tolerancias};
use crate::desenho::{self, Folha, Origem};
use crate::exportar::{self, Conteudo};
use crate::montagem::{Formas, Montagem};
use crate::filho;
use crate::pasta::Pasta;
use crate::registro::{ler_comandos, Registro};
use crate::topologia::{self, Resumo};
use crate::{r6, r6v, ErroApi, API_VERSAO};
use fenkra_conversor::arvore::{self, Arquivo, Grandeza, Parametro, Peca};
use fenkra_core::{Document, FeatureKind, Unit};
use fenkra_kernel::Shape;
use fenkra_solidos::{recompute_cached, RecomputeResult, Status};
use serde_json::{json, Value};
use std::path::PathBuf;

/// Todos os comandos que existem. Nada fora desta lista roda, e nenhum deles interpreta código.
pub const COMANDOS: [&str; 83] = [
    "versao",
    "comandos",
    "formatos",
    "nova_peca",
    "abrir",
    "salvar",
    "exportar",
    "arvore",
    "relatorio",
    "parametros",
    "definir_parametro",
    "criar_plano",
    "criar_esboco",
    "extrudar",
    "furar",
    "filetar",
    "chanfrar",
    "desfazer",
    "recalcular",
    "medir",
    "ver",
    "topologia",
    "features",
    "comparar",
    "reproduzir",
    "registro",
    "adicionar",
    "selecionar",
    "biblioteca",
    "verificar",
    "definir_chapa",
    "nova_montagem",
    "inserir_componente",
    "restringir",
    "mover_componente",
    "montagem",
    "bom",
    "salvar_montagem",
    "lista_de_corte",
    "inserir_da_biblioteca",
    "ajuda",
    "soldar",
    "lista_de_solda",
    "escada_guarda",
    "soldar_juntas",
    "editar_membros",
    "analisar_estrutura",
    "interferencias",
    "verificar_soldas",
    "verificar_rebites",
    "detalhar",
    "criar_desenho",
    "adicionar_vista",
    "cotar",
    "anotar_solda",
    "balonar",
    "adicionar_tabela",
    "desenho",
    "exportar_desenho",
    "salvar_desenho",
    "pacote_fabrica",
    "custos",
    "colorir",
    "criar_junta",
    "limitar_junta",
    "mover_junta",
    "acoplar_juntas",
    "conferir_interferencia",
    "simular_mecanismo",
    "tensao_no_mecanismo",
    "criar_prendedores",
    "verificar_prendedores",
    "quatro_barras",
    "simular_pessoa",
    "vincular",
    "atualizar_vinculos",
    "abrir_montagem",
    "publicacoes",
    "salvar_recurso",
    "recursos",
    "roteiro",
    "inserir_recurso",
    "atualizar_recurso",
];

/// Os que mudam o modelo: são estes que entram no registro e que `reproduzir` aceita.
pub const COMANDOS_DE_MODELO: [&str; 34] = [
    "criar_prendedores",
    "editar_membros",
    "escada_guarda",
    "soldar_juntas",
    "soldar",
    "nova_peca",
    "definir_parametro",
    "criar_plano",
    "criar_esboco",
    "extrudar",
    "furar",
    "filetar",
    "chanfrar",
    "desfazer",
    "abrir",
    "adicionar",
    "definir_chapa",
    "nova_montagem",
    "inserir_componente",
    "restringir",
    "mover_componente",
    "inserir_da_biblioteca",
    "colorir",
    "criar_junta",
    "limitar_junta",
    "mover_junta",
    "acoplar_juntas",
    "vincular",
    "atualizar_vinculos",
    "abrir_montagem",
    "quatro_barras",
    "simular_pessoa",
    "inserir_recurso",
    "atualizar_recurso",
];

const LEITURA_PECA: [&str; 2] = ["fkx", "fkp"];
const LEITURA_ALVO: [&str; 4] = ["step", "stp", "fkx", "fkp"];

/// Onde roda a leitura de STEP.
#[derive(Clone, Debug)]
pub enum Isolamento {
    /// no próprio processo: testes e o filho
    Local,
    /// no programa indicado, chamado com `--filho`
    Processo(PathBuf),
}

mod estrutural;
mod projeto;
mod recurso;
pub(crate) mod roteiro;

/// A peça é uma árvore enquanto couber no formato aberto. Um `.fkp` com comando fora dele continua
/// medindo e exportando, mas não recebe item novo: gravar pela árvore perderia o que ficou de fora.
#[derive(Clone)]
enum Modelo {
    Arvore(Peca),
    Documento(Box<Document>),
}

struct Calculado {
    doc: Document,
    r: RecomputeResult,
    /// forma final deste cálculo: o cache muda quando um comando recusado é montado para conferência
    forma: Option<Shape>,
}

pub struct Sessao {
    pasta: Pasta,
    isolamento: Isolamento,
    modelo: Option<Modelo>,
    calculado: Option<Calculado>,
    /// estado anterior a cada comando, para `desfazer`: a peça e a montagem
    historico: Vec<(Option<Modelo>, Option<Montagem>)>,
    /// liga o artefato da sequência de comandos
    registrar: bool,
    registro: Option<Registro>,
    ultima_comparacao: Option<Value>,
    /// montagem em edição (B420), ao lado da peça
    montagem: Option<Montagem>,
    /// forma de cada peça usada na montagem, por arquivo
    formas: Formas,
    /// desenho em edição
    folha: Option<Folha>,
    /// B627: pedidos que se refazem quando um parâmetro muda
    geradores: Vec<estrutural::Gerador>,
    /// B636: envoltória e apoios gravados no arquivo aberto
    envoltoria: Option<estrutural::Lembrada>,
    /// B627: resultados por comando entre um cálculo e outro (só o que mudou é refeito)
    cache: fenkra_solidos::Cache,
}

fn arquivo_de(peca: &Peca) -> Arquivo {
    Arquivo {
        formato: arvore::NOME_FORMATO.into(),
        format_version: fenkra_core::formato::Tipo::Arvore.versao_atual(),
        gerador: format!("Fenkra {}", env!("CARGO_PKG_VERSION")),
        unidades: "mm".into(),
        pecas: vec![peca.clone()],
        montagem: None,
        fora: vec![],
    }
}

fn texto(args: &Value, chave: &str) -> Result<String, ErroApi> {
    args[chave]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| ErroApi::argumento(format!("falta o texto `{chave}`")))
}

fn expressao(args: &Value, chave: &str) -> Result<String, ErroApi> {
    match &args[chave] {
        Value::String(s) => Ok(s.clone()),
        Value::Number(n) => Ok(n.to_string()),
        _ => Err(ErroApi::argumento(format!(
            "falta `{chave}` (número ou expressão)"
        ))),
    }
}

/// Acrescenta os campos do diagnóstico acionável (B419) ao status do item.
fn juntar(destino: &mut Value, diag: Value) {
    if let (Some(d), Value::Object(o)) = (destino.as_object_mut(), diag) {
        d.extend(o);
    }
}

fn status_json(s: Option<&Status>) -> Value {
    match s {
        Some(Status::Ok) | None => json!({ "status": "ok" }),
        Some(Status::Warning(m)) => json!({ "status": "aviso", "mensagem": m }),
        Some(Status::Error(m)) => json!({ "status": "erro", "mensagem": m }),
        Some(Status::Inactive) => json!({ "status": "inativo" }),
    }
}

/// Valida a árvore inteira pelo mesmo caminho de um arquivo aberto: esquema publicado, depois leitura.
fn validar(arquivo: &Value) -> Result<Peca, ErroApi> {
    let lido = arvore::ler_texto(&arquivo.to_string())
        .map_err(|e| ErroApi::novo("arvore", e.to_string()))?;
    lido.pecas
        .into_iter()
        .next()
        .ok_or_else(|| ErroApi::novo("arvore", "arquivo sem peça"))
}

impl Sessao {
    pub fn nova(pasta: Pasta, isolamento: Isolamento) -> Sessao {
        Sessao {
            pasta,
            isolamento,
            modelo: None,
            calculado: None,
            historico: vec![],
            registrar: false,
            registro: None,
            ultima_comparacao: None,
            montagem: None,
            formas: Formas::default(),
            folha: None,
            geradores: vec![],
            envoltoria: None,
            cache: Default::default(),
        }
    }

    /// Liga o artefato com a sequência de comandos (`comandos/sessao-NNN.jsonl`).
    pub fn com_registro(mut self) -> Sessao {
        self.registrar = true;
        self
    }

    pub fn pasta(&self) -> &Pasta {
        &self.pasta
    }

    /// Monta a sessão do filho a partir do pedido.
    pub(crate) fn de_pedido(pedido: &Value) -> Result<Sessao, ErroApi> {
        let mut s = Sessao::nova(Pasta::nova(texto(pedido, "pasta")?)?, Isolamento::Local);
        if let Some(t) = pedido["peca"].as_str() {
            s.modelo = Some(Modelo::Arvore(validar(
                &serde_json::from_str::<Value>(t)
                    .map_err(|e| ErroApi::novo("arvore", e.to_string()))?,
            )?));
        } else if let Some(t) = pedido["documento"].as_str() {
            s.modelo = Some(Modelo::Documento(Box::new(
                Document::from_json(t).map_err(|e| ErroApi::novo("leitura", e.to_string()))?,
            )));
        }
        Ok(s)
    }

    /// Executa um comando da lista. Só o que deu certo e muda o modelo entra no registro.
    pub fn executar(&mut self, comando: &str, args: &Value) -> Result<Value, ErroApi> {
        // um comando de desenho consulta a mesma peça dezenas de vezes
        let _memoria = fenkra_solidos::lembrar_estrutura();
        let args = if args.is_null() { &json!({}) } else { args };
        if !args.is_object() {
            return Err(ErroApi::argumento("`args` deve ser um objeto"));
        }
        let resultado = match comando {
            "versao" => Ok(
                json!({ "api": API_VERSAO, "programa": env!("CARGO_PKG_VERSION"), "kernel": fenkra_kernel::AVAILABLE }),
            ),
            "comandos" => Ok(json!({ "comandos": COMANDOS.as_slice(), "ajuda": "use ajuda com `comando` para ver os campos e um exemplo de cada um" })),
            "formatos" => Ok(crate::exportar::formatos()),
            "ajuda" => crate::ajuda::comando(args.get("comando").and_then(Value::as_str)),
            "soldar" => self.adicionar("solda", "solda", "Solda", args),
            "lista_de_solda" => self.lista_de_solda(),
            "escada_guarda" => self.escada_guarda(args),
            "soldar_juntas" => self.soldar_juntas(args),
            "editar_membros" => self.editar_membros(args),
            "analisar_estrutura" => self.analisar_estrutura(args),
            "interferencias" => self.interferencias(args),
            "verificar_soldas" => self.verificar_soldas(args),
            "verificar_rebites" => verificar_rebites(args),
            "detalhar" => self.detalhar(args),
            "criar_desenho" => self.criar_desenho(args),
            "adicionar_vista" | "cotar" | "anotar_solda" | "balonar" | "adicionar_tabela" => self.mudar_folha(comando, args),
            "desenho" => self.folha()?.estado(),
            "exportar_desenho" => {
                campos(args, &["arquivo", "sobrescrever", "versao_dwg"])?;
                let arquivo = texto(args, "arquivo")?;
                let versao = desenho::versao_dwg(&args["versao_dwg"])?;
                self.folha()?.exportar(&self.pasta, &arquivo, args["sobrescrever"].as_bool().unwrap_or(false), versao)
            }
            "salvar_desenho" => {
                campos(args, &["arquivo", "sobrescrever"])?;
                let arquivo = texto(args, "arquivo")?;
                self.folha()?.salvar(&self.pasta, &arquivo, args["sobrescrever"].as_bool().unwrap_or(false))
            }
            "nova_peca" => self.nova_peca(args),
            "abrir" => self.abrir(args),
            "salvar" => self.salvar(args),
            "exportar" => self.exportar(args),
            "pacote_fabrica" => self.pacote_fabrica(args),
            "custos" => self.custos(args),
            "arvore" => self.arvore(),
            "relatorio" => self.relatorio(),
            "parametros" => self.parametros(),
            "definir_parametro" => self.definir_parametro(args),
            "criar_plano" => self.criar_plano(args),
            "definir_chapa" => self.definir_chapa(args),
            "nova_montagem" => self.nova_montagem(args),
            "inserir_componente" => self.inserir_componente(args),
            "restringir" => self.mudar_montagem(|m, f| m.restringir(f, args)),
            "mover_componente" => self.mudar_montagem(|m, _| m.mover(args)),
            "montagem" => {
                let formas = &self.formas;
                self.montagem.as_ref().map(|m| m.estado(formas)).ok_or_else(|| ErroApi::novo("sem_montagem", "nenhuma montagem em edição; use `nova_montagem`"))
            }
            "bom" => {
                let raiz = self.pasta.raiz().to_path_buf();
                let formas = &self.formas;
                match &self.montagem {
                    Some(m) => m.bom(&raiz, args, formas),
                    None => Err(ErroApi::novo("sem_montagem", "nenhuma montagem em edição; use `nova_montagem`")),
                }
            }
            "salvar_montagem" => self.salvar_montagem(args),
            "abrir_montagem" => self.abrir_montagem(args),
            "criar_junta" => {
                campos(args, &["tipo", "a", "b", "limites", "passo", "id", "nome"])?;
                self.mudar_montagem(|m, f| m.criar_junta(f, args))
            }
            "limitar_junta" => {
                campos(args, &["junta", "limites"])?;
                self.mudar_montagem(|m, _| m.limitar_junta(args))
            }
            "mover_junta" => {
                campos(args, &["junta", "grau", "valor"])?;
                self.mudar_montagem(|m, _| m.mover_junta(args))
            }
            "acoplar_juntas" => {
                campos(args, &["tipo", "a", "b", "razao", "id"])?;
                self.mudar_montagem(|m, _| m.acoplar(args))
            }
            "conferir_interferencia" => {
                campos(args, &["tolerancia", "contato", "varrer"])?;
                let raiz = self.pasta.raiz().to_path_buf();
                match &self.montagem {
                    Some(m) => m.conferir_interferencia(&raiz, &self.formas, args),
                    None => Err(ErroApi::novo("sem_montagem", "nenhuma montagem em edição; use `nova_montagem`. Dentro de uma peça estrutural, use `interferencias`")),
                }
            }
            "simular_mecanismo" => {
                campos(args, &["duracao", "quadros", "passo", "gravidade", "comandos", "esforcos", "forcas", "atritos", "contatos", "inicio", "segurar"])?;
                let Some(m) = &self.montagem else {
                    return Err(ErroApi::novo("sem_montagem", "nenhuma montagem em edição; use `nova_montagem`"));
                };
                let doc = |arq: &str| Document::from_json(&self.pasta.ler_texto(arq, &LEITURA_PECA)?).map_err(|e| ErroApi::novo("leitura", format!("'{arq}': {e}")));
                m.simular_mecanismo(&self.formas, doc, args)
            }
            "tensao_no_mecanismo" => self.tensao_no_mecanismo(args),
            "criar_prendedores" => self.criar_prendedores(args),
            "verificar_prendedores" => self.verificar_prendedores(args),
            "quatro_barras" => self.quatro_barras(args),
            "simular_pessoa" => self.simular_pessoa(args),
            "colorir" => self.colorir(args),
            "vincular" => self.vincular(args),
            "atualizar_vinculos" => self.atualizar_vinculos(args),
            "publicacoes" => self.publicacoes(args),
            "salvar_recurso" => self.salvar_recurso(args),
            "recursos" => self.recursos(args),
            "roteiro" => self.roteiro(args),
            "inserir_recurso" => self.inserir_recurso(args),
            "atualizar_recurso" => self.atualizar_recurso(args),
            "lista_de_corte" => self.lista_de_corte(),
            "inserir_da_biblioteca" => self.inserir_da_biblioteca(args),
            "criar_esboco" => self.adicionar("esboco", "esboco", "Esboço", args),
            "extrudar" => self.adicionar("extrusao", "extrusao", "Extrusão", args),
            "furar" => self
                .adicionar("furo", "furo", "Furo", &com_padrao(args, "forma", json!({ "tipo": "simples" })))
                .map(|mut r| {
                    if args["cabeca"] == "sextavada" && r.is_object() {
                        r["aviso"] = json!(fenkra_solidos::furo_norma::SUGESTAO_SOQUETE);
                    }
                    r
                }),
            "filetar" => self.adicionar("filete", "filete", "Filete", args),
            "chanfrar" => self.adicionar("chanfro", "chanfro", "Chanfro", args),
            "desfazer" => self.desfazer(),
            "recalcular" => self.recalcular(),
            "medir" => self.medir(),
            "ver" => self.ver(args),
            "topologia" => self.topologia(args),
            "features" => self.features(args),
            "comparar" => self.comparar(args),
            "reproduzir" => self.reproduzir(args),
            "registro" => Ok(self.registro_json()),
            "adicionar" => self.adicionar_tipo(args),
            "selecionar" => self.selecionar(args),
            "biblioteca" => crate::biblioteca::consultar(args),
            "verificar" => self.verificar(args),
            _ => Err(ErroApi::novo(
                "comando_desconhecido",
                format!("comando '{comando}' não existe; {}", crate::ajuda::parecidos(comando)),
            )),
        }?;
        // o estudo das barras só lê; o que muda o modelo é criar
        let so_leitura = comando == "quatro_barras" && args["acao"] != "criar";
        if COMANDOS_DE_MODELO.contains(&comando) && !so_leitura {
            self.anotar(comando, args)?;
        }
        Ok(resultado)
    }

    /// Põe um comando de modelo no registro, se ele estiver ligado.
    fn anotar(&mut self, comando: &str, args: &Value) -> Result<(), ErroApi> {
        if !self.registrar {
            return Ok(());
        }
        if self.registro.is_none() {
            self.registro = Some(Registro::novo(&self.pasta)?);
        }
        if let Some(r) = &mut self.registro {
            r.anotar(comando, args)?;
        }
        Ok(())
    }

    /// Texto do que foi registrado até agora, para o recurso do servidor.
    pub fn registro_json(&self) -> Value {
        match &self.registro {
            Some(r) => json!({ "arquivo": r.caminho(), "comandos": r.linhas() }),
            None => json!({ "arquivo": null, "comandos": [] }),
        }
    }

    // ------------------------------------------------------------------ modelo

    fn trocar(&mut self, novo: Modelo) {
        self.historico.push((self.modelo.take(), self.montagem.clone()));
        self.modelo = Some(novo);
        self.calculado = None;
    }

    fn peca(&self) -> Result<&Peca, ErroApi> {
        match &self.modelo {
            Some(Modelo::Arvore(p)) => Ok(p),
            Some(Modelo::Documento(_)) => Err(ErroApi::novo("arvore_incompleta", "esta peça tem comandos fora do formato aberto: ela mede, muda parâmetro e exporta, mas não recebe item novo")),
            None => Err(ErroApi::novo("sem_peca", "nenhuma peça aberta; use `nova_peca` ou `abrir`")),
        }
    }

    fn calcular(&mut self) -> Result<&Calculado, ErroApi> {
        if self.calculado.is_none() {
            // listas e conferências reaproveitam os membros e cordões que o cálculo guardar
            self.cache.registrar_estrutura = true;
            let doc = match &self.modelo {
                Some(Modelo::Arvore(p)) => {
                    arvore::ler_peca_com(p, &mut self.cache)
                        .map_err(|e| ErroApi::novo("arvore", e.to_string()))?
                        .doc
                }
                Some(Modelo::Documento(d)) => (**d).clone(),
                None => {
                    return Err(ErroApi::novo(
                        "sem_peca",
                        "nenhuma peça aberta; use `nova_peca` ou `abrir`",
                    ))
                }
            };
            let r = recompute_cached(&doc, &mut self.cache);
            let forma = self.cache.forma_final(&doc);
            self.calculado = Some(Calculado { doc, r, forma });
        }
        Ok(self.calculado.as_ref().expect("acabou de calcular"))
    }

    fn forma(&mut self) -> Result<Shape, ErroApi> {
        let c = self.calcular()?;
        c.forma
            .as_ref()
            .map(|f| f.sem_malha())
            .ok_or_else(|| ErroApi::novo("sem_solido", "a peça ainda não tem sólido"))
    }

    fn nova_peca(&mut self, args: &Value) -> Result<Value, ErroApi> {
        self.geradores.clear();
        self.cache = Default::default();
        self.envoltoria = None;
        let nome = args["nome"].as_str().unwrap_or("Peça").to_string();
        self.trocar(Modelo::Arvore(Peca {
            id: "peca".into(),
            nome: nome.clone(),
            parametros: vec![],
            corpos: vec![],
            referencias: vec![],
            arvore: vec![],
            ativos: None,
            chapa: None,
            recursos: vec![],
        }));
        Ok(json!({ "nome": nome }))
    }

    fn abrir(&mut self, args: &Value) -> Result<Value, ErroApi> {
        self.geradores.clear();
        self.cache = Default::default();
        self.envoltoria = None;
        let arquivo = texto(args, "arquivo")?;
        let conteudo = self.pasta.ler_texto(&arquivo, &LEITURA_PECA)?;
        let (modelo, fora) = if arquivo.to_ascii_lowercase().ends_with(".fkx") {
            let lido =
                arvore::ler_texto(&conteudo).map_err(|e| ErroApi::novo("arvore", e.to_string()))?;
            let fora = lido.fora.clone();
            let [peca] = <[Peca; 1]>::try_from(lido.pecas)
                .map_err(|_| ErroApi::novo("arvore", "este comando abre arquivo de uma peça só"))?;
            (Modelo::Arvore(peca), fora)
        } else {
            let doc = Document::from_json(&conteudo)
                .map_err(|e| ErroApi::novo("leitura", format!("'{arquivo}': {e}")))?;
            if doc.formato_futuro() {
                return Err(ErroApi::novo(
                    "formato",
                    "o arquivo veio de um Fenkra mais novo",
                ));
            }
            self.envoltoria = estrutural::Lembrada::de(&doc);
            let e = arvore::exportar_peca(&doc);
            if e.fora.is_empty() {
                (Modelo::Arvore(e.peca), vec![])
            } else {
                let fora = e.fora.iter().map(|f| f.texto()).collect();
                (Modelo::Documento(Box::new(doc)), fora)
            }
        };
        self.trocar(modelo);
        Ok(
            json!({ "arquivo": arquivo, "editavel": matches!(self.modelo, Some(Modelo::Arvore(_))), "fora": fora }),
        )
    }

    fn arvore(&mut self) -> Result<Value, ErroApi> {
        let peca = self.peca()?;
        serde_json::to_value(arquivo_de(peca)).map_err(|e| ErroApi::novo("arvore", e.to_string()))
    }

    fn salvar(&mut self, args: &Value) -> Result<Value, ErroApi> {
        let arquivo = texto(args, "arquivo")?;
        let sobrescrever = args["sobrescrever"].as_bool().unwrap_or(false);
        let fkx = arquivo.to_ascii_lowercase().ends_with(".fkx");
        let (conteudo, fora) = if fkx {
            match &self.modelo {
                Some(Modelo::Arvore(p)) => (
                    serde_json::to_string_pretty(&arquivo_de(p))
                        .map_err(|e| ErroApi::novo("gravacao", e.to_string()))?,
                    vec![],
                ),
                _ => {
                    let doc = self.calcular()?.doc.clone();
                    let e = arvore::exportar_peca(&doc);
                    let fora: Vec<String> = e.fora.iter().map(|f| f.texto()).collect();
                    (
                        serde_json::to_string_pretty(&e.arquivo())
                            .map_err(|e| ErroApi::novo("gravacao", e.to_string()))?,
                        fora,
                    )
                }
            }
        } else {
            // o .fkp leva a geometria do recurso de usuário, mas não de onde ela veio (B496)
            let ligados: Vec<String> = match &self.modelo {
                Some(Modelo::Arvore(p)) => p.recursos.iter().map(|r| format!("vínculo do recurso '{}' com '{}': grave também em .fkx para poder atualizar", r.id, r.recurso)).collect(),
                _ => vec![],
            };
            let mut doc = self.calcular()?.doc.clone();
            if let (Some(Modelo::Arvore(_)), Some(l)) = (&self.modelo, &self.envoltoria) {
                l.repor(&mut doc);
            }
            (doc.to_json(), ligados)
        };
        self.pasta
            .gravar(&arquivo, &LEITURA_PECA, sobrescrever, |p| {
                std::fs::write(p, &conteudo).map_err(|e| ErroApi::novo("gravacao", e.to_string()))
            })?;
        Ok(json!({ "arquivo": arquivo, "fora": fora }))
    }

    fn exportar(&mut self, args: &Value) -> Result<Value, ErroApi> {
        let arquivo = texto(args, "arquivo")?;
        let sobrescrever = args["sobrescrever"].as_bool().unwrap_or(false);
        let versao = desenho::versao_dwg(&args["versao_dwg"])?;
        // a montagem vai quando pedida, ou quando é o único que há para exportar
        let montagem = args["montagem"].as_bool().unwrap_or(self.modelo.is_none() && self.montagem.is_some());
        if montagem {
            let (nome, forma) = self.forma_da_montagem()?;
            return exportar::exportar(&self.pasta, &Conteudo::Montagem(nome, forma), &arquivo, sobrescrever, versao);
        }
        let forma = self.forma()?;
        let doc = self.calcular()?.doc.clone();
        let cache = std::cell::RefCell::new(&mut self.cache);
        exportar::exportar(&self.pasta, &Conteudo::Peca(&doc, forma, &cache), &arquivo, sobrescrever, versao)
    }

    /// B612: o projeto da pasta (`projeto`, ou quando não há nada em edição), a montagem em edição
    /// (`montagem`, ou quando é o que há) ou a peça aberta.
    fn pacote_fabrica(&mut self, args: &Value) -> Result<Value, ErroApi> {
        campos(args, &["saida", "sobrescrever", "projeto", "montagem", "so_liberadas", "regra", "gerar_com_faltas"])?;
        let projeto = args["projeto"].as_bool().unwrap_or(self.modelo.is_none() && self.montagem.is_none());
        let montagem = args["montagem"].as_bool().unwrap_or(self.modelo.is_none() && self.montagem.is_some());
        let origem = if projeto {
            crate::fabrica::do_projeto_da_pasta(&self.pasta, args["so_liberadas"].as_bool().unwrap_or(true))?
        } else if montagem {
            let asm = self.montagem_mut()?.asm.clone();
            crate::fabrica::da_montagem(&self.pasta, &asm)?
        } else {
            let doc = self.calcular()?.doc.clone();
            let nome = doc.name.clone();
            fenkra_pacote::fabrica::de_documentos(&nome, vec![fenkra_pacote::fabrica::PecaFabrica::solta(doc, 1)])
        };
        crate::fabrica::pacote(&self.pasta, &origem, args)
    }

    /// B118: custo da montagem (`montagem`: arquivo .fka, ou true para a em edição) ou da peça aberta.
    fn custos(&mut self, args: &Value) -> Result<Value, ErroApi> {
        campos(args, &["modelo", "modelo_exemplo", "quantidade", "montagem", "saida", "sobrescrever"])?;
        if let Some(a) = args["modelo_exemplo"].as_str() {
            return crate::custos::gravar_exemplo(&self.pasta, a, args["sobrescrever"].as_bool().unwrap_or(false));
        }
        if let Some(a) = args["montagem"].as_str() {
            let caminho = self.pasta.para_ler(a, &["fka"])?;
            let texto = self.pasta.ler_texto(a, &["fka"])?;
            let asm = fenkra_montagem::Assembly::from_json(&texto).map_err(|e| ErroApi::novo("leitura", format!("'{a}': {e}")))?;
            let dir = caminho.parent().unwrap_or(self.pasta.raiz());
            return crate::custos::custos(&self.pasta, crate::custos::Alvo::Montagem(&asm, dir), args);
        }
        if args["montagem"].as_bool().unwrap_or(self.modelo.is_none() && self.montagem.is_some()) {
            let asm = self.montagem_mut()?.asm.clone();
            return crate::custos::custos(&self.pasta, crate::custos::Alvo::Montagem(&asm, self.pasta.raiz()), args);
        }
        let doc = self.calcular()?.doc.clone();
        crate::custos::custos(&self.pasta, crate::custos::Alvo::Peca(&doc), args)
    }

    fn forma_da_montagem(&mut self) -> Result<(String, Shape), ErroApi> {
        let m = self.montagem_mut()?;
        let asm = m.asm.clone();
        let mut tudo = Shape::empty();
        for n in &asm.nodes {
            let fenkra_montagem::NodeKind::Part { path } = &n.kind else { continue };
            let Some(s) = self.formas.0.get(path).and_then(|s| fenkra_montagem::view::posicionado(s.clone(), &n.placement)) else { continue };
            tudo = if tudo.is_null() { s } else { tudo.compound(&s) };
        }
        if tudo.is_null() {
            return Err(ErroApi::novo("sem_solido", "a montagem não tem componentes: use inserir_componente"));
        }
        Ok((asm.name.clone(), tudo))
    }

    // ------------------------------------------------------------------ solda

    /// Um item por cordão: perna, padrão, caminhos, comprimento e quanto é de fato soldado.
    fn lista_de_solda(&mut self) -> Result<Value, ErroApi> {
        let c = self.calcular()?;
        let doc = c.doc.clone();
        // cordão que não saiu não some calado da lista
        let mut falhas = vec![];
        for f in &doc.features {
            if let (FeatureKind::StructWeld(_), Some(Status::Error(m) | Status::Warning(m))) = (&f.kind, c.r.status.get(&f.id)) {
                falhas.push(json!({ "nome": f.name, "mensagem": m }));
            }
        }
        let cordoes = fenkra_solidos::weld_beads(&doc);
        if cordoes.is_empty() && falhas.is_empty() {
            return Err(ErroApi::novo("sem_solda", "a peça não tem cordão de solda: use soldar com um ponto em cada face (selecionar alvo=faces dá os pontos)"));
        }
        let linhas: Vec<Value> = cordoes
            .iter()
            .enumerate()
            .map(|(i, c)| {
                json!({
                    "item": i + 1, "nome": doc.feature(c.feature).map(|f| f.name.clone()), "tipo": "filete", "perna": r6(c.perna),
                    "intermitente": c.intermitente(), "trecho": r6(c.comprimento_trecho), "vao": r6(c.vao), "alternado": c.alternado,
                    "caminhos": c.caminhos.len(), "trechos": c.trechos(), "comprimento": r6(c.comprimento_total()),
                    "comprimento_soldado": r6(c.comprimento_soldado()), "volume": r6(c.volume), "folga": r6(c.folga),
                })
            })
            .collect();
        let total: f64 = cordoes.iter().map(|c| c.comprimento_soldado()).sum();
        let mut saida = json!({ "linhas": linhas, "comprimento_soldado_total": r6(total) });
        if !falhas.is_empty() {
            saida["com_problema"] = json!(falhas);
        }
        Ok(saida)
    }

    /// B631: aproveitamento de cada cordão com os esforços do pórtico. Apoios, cargas e pontas articuladas
    /// vêm guardados na peça; os informados aqui valem só para esta conta.
    fn verificar_soldas(&mut self, args: &Value) -> Result<Value, ErroApi> {
        use fenkra_solidos::st_portico_doc::CasoPortico;
        use fenkra_solidos::st_verifica_solda as vs;
        const PROPRIOS: [&str; 7] = ["fw", "fy", "apoios", "cargas", "distribuidas", "articuladas", "peso_proprio"];
        let todos: Vec<&str> = PROPRIOS.into_iter().chain(estrutural::CAMPOS_DA_ANALISE).collect();
        campos(args, &todos)?;
        let envoltoria = estrutural::CAMPOS_DA_ANALISE.iter().any(|c| !args[*c].is_null());
        if envoltoria && ["cargas", "distribuidas", "articuladas", "peso_proprio"].iter().any(|c| !args[*c].is_null()) {
            return Err(ErroApi::argumento("com os campos da análise (piso, escada, guarda...), as cargas saem deles: tire `cargas`, `distribuidas`, `articuladas` e `peso_proprio`"));
        }
        let mut doc = self.calcular()?.doc.clone();
        let mut op = vs::Opcoes::default();
        for (nome, v) in [("fw", &mut op.fw), ("fy", &mut op.fy)] {
            if !args[nome].is_null() {
                *v = args[nome].as_f64().filter(|x| *x > 0.).ok_or_else(|| ErroApi::argumento(format!("`{nome}` deve ser um número positivo (MPa)")))?;
            }
        }
        let vetor = |v: &Value, que: &str| -> Result<[f64; 3], ErroApi> {
            let a = v.as_array().filter(|a| a.len() == 3).ok_or_else(|| ErroApi::argumento(format!("{que} deve ter três números")))?;
            let mut r = [0.; 3];
            for (k, x) in a.iter().enumerate() {
                r[k] = x.as_f64().ok_or_else(|| ErroApi::argumento(format!("{que} deve ter três números")))?;
            }
            Ok(r)
        };
        let mut caso = CasoPortico::ler(&doc);
        let lista = |nome: &str| -> Result<Vec<Value>, ErroApi> {
            match &args[nome] {
                Value::Null => Ok(vec![]),
                Value::Array(a) => Ok(a.clone()),
                _ => Err(ErroApi::argumento(format!("`{nome}` deve ser uma lista"))),
            }
        };
        if !args["apoios"].is_null() {
            caso.apoios.clear();
        }
        // na envoltória os apoios seguem o formato de `analisar_estrutura`
        for a in if envoltoria { vec![] } else { lista("apoios")? } {
            let g = match a["tipo"].as_str().unwrap_or("engaste") {
                "engaste" => [true; 6],
                "rotula" => [true, true, true, false, false, false],
                t => return Err(ErroApi::argumento(format!("apoio '{t}': use engaste ou rotula"))),
            };
            caso.por_apoio(vetor(&a["ponto"], "o ponto do apoio")?, Some(g));
        }
        if !args["cargas"].is_null() {
            caso.cargas_nos.clear();
        }
        for c in lista("cargas")? {
            let f = vetor(&c["forca"], "a força (N)")?;
            caso.por_carga(vetor(&c["ponto"], "o ponto da carga")?, [f[0], f[1], f[2], 0., 0., 0.]);
        }
        // barra pelo nome do comando e o número da linha (a partir de 1); sem linha, todas
        let barras = |v: &Value| -> Result<Vec<(fenkra_core::Id, usize)>, ErroApi> {
            let nome = texto(v, "barra")?;
            let f = doc.features.iter().find(|f| f.name == nome && matches!(f.kind, FeatureKind::StructMember(_))).ok_or_else(|| ErroApi::argumento(format!("não há barra chamada '{nome}'")))?;
            let todas: Vec<usize> = fenkra_solidos::st_frames::eixos_do_membro(&doc, f.id).iter().map(|m| m.line).collect();
            match v["linha"].as_u64() {
                None => Ok(todas.into_iter().map(|l| (f.id, l)).collect()),
                Some(l) if l > 0 && todas.contains(&(l as usize - 1)) => Ok(vec![(f.id, l as usize - 1)]),
                Some(l) => Err(ErroApi::argumento(format!("'{nome}' não tem a linha {l}"))),
            }
        };
        if !args["distribuidas"].is_null() {
            caso.cargas_barras.clear();
        }
        for d in lista("distribuidas")? {
            let q = vetor(&d["q"], "a carga distribuída (N/mm)")?;
            barras(&d)?.into_iter().for_each(|l| caso.por_q(l, q));
        }
        if !args["articuladas"].is_null() {
            caso.articuladas.clear();
        }
        for a in lista("articuladas")? {
            let (i, f) = match a["ponta"].as_str().unwrap_or("ambas") {
                "inicio" => (true, false),
                "fim" => (false, true),
                "ambas" => (true, true),
                p => return Err(ErroApi::argumento(format!("ponta '{p}': use inicio, fim ou ambas"))),
            };
            for l in barras(&a)? {
                if i {
                    caso.por_articulacao(l, false, true);
                }
                if f {
                    caso.por_articulacao(l, true, true);
                }
            }
        }
        if let Some(p) = args["peso_proprio"].as_bool() {
            caso.peso_proprio = p;
        }
        let mut extra = None;
        let (v, combinacoes, ligacoes) = if envoltoria {
            let vars = self.variaveis()?;
            let (casos, fora, quem, avisos) = estrutural::casos_para_solda(&doc, &vars, args, self.envoltoria.as_ref())?;
            extra = Some((casos.iter().map(|c| c.0.clone()).collect::<Vec<_>>(), quem, avisos));
            let memoria = self.cache.semear_estrutura(&doc);
            let (v, de, lig) = fenkra_solidos::st_envoltoria::verificar_envoltoria(&doc, &casos, &op, &fora, &|| false).map_err(|m| ErroApi::novo("analise", m))?;
            drop(memoria);
            (v, de, lig)
        } else {
            caso.gravar(&mut doc);
            let memoria = self.cache.semear_estrutura(&doc);
            let v = vs::verificar_documento(&doc, &op);
            let lig = fenkra_solidos::st_verifica_ligacao::verificar_ligacoes(&doc);
            drop(memoria);
            (v, vec![], lig)
        };
        if v.is_empty() && ligacoes.is_empty() {
            return Err(ErroApi::novo("sem_solda", "a peça não tem cordão de solda: use soldar com um ponto em cada face (selecionar alvo=faces dá os pontos)"));
        }
        let (ok, ruins, sem) = vs::contagem(&v);
        let ponto = |p: [f64; 3]| p.map(r6);
        let linhas: Vec<Value> = v
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let mut l = json!({
                    "nome": s.nome, "pecas": s.pecas, "perna": r6(s.perna), "comprimento_soldado": r6(s.comprimento),
                    "estado": match &s.estado { vs::Estado::Verificada => "verificada", vs::Estado::Reprovada => "reprovada", vs::Estado::NaoVerificada(_) => "nao_verificada" },
                    "avisos": s.avisos,
                });
                if let vs::Estado::NaoVerificada(m) = &s.estado {
                    l["motivo"] = json!(m);
                }
                if let Some(p) = &s.parede {
                    l["parede_do_tubo"] = json!({ "aproveitamento": p.aproveitamento.map(r6), "manda": p.manda, "conta": p.conta, "nao_verificado": p.falta });
                }
                if let Some(e) = s.espessura {
                    l["espessura"] = json!(r6(e));
                    l["perna_minima"] = json!(vs::perna_minima(e - 0.02));
                    l["perna_maxima_na_borda"] = json!(r6(vs::perna_maxima(e)));
                }
                if let Some(u) = s.aproveitamento {
                    l["aproveitamento"] = json!(r6(u));
                    l["perna_necessaria"] = json!(s.perna_necessaria.map(r6));
                    l["esforcos"] = json!({ "n": r6(s.n), "v": r6(s.v), "t": r6(s.t), "m": r6(s.m), "centro": ponto(s.centro) });
                    l["pior_ponto"] = json!({ "ponto": ponto(s.pior_ponto), "forca_por_mm": r6(s.q), "resistencia_por_mm": r6(s.q_rd) });
                    l["conta"] = json!(s.conta);
                    if let Some(c) = combinacoes.get(i) {
                        l["combinacao"] = json!(c);
                    }
                }
                l
            })
            .collect();
        let mut saida = json!({
            "verificadas": ok, "reprovadas": ruins, "nao_verificadas": sem, "linhas": linhas,
            "fw": op.fw, "fy": op.fy, "aviso": vs::AVISO,
            "memorial": vs::memorial(&v, &op) + &fenkra_solidos::st_verifica_ligacao::memorial(&ligacoes),
            "ligacoes": ligacoes.iter().map(fenkra_solidos::st_verifica_ligacao::LigacaoVerificada::json).collect::<Vec<_>>(),
            "tempos_s": vs::tempos().into_iter().map(|(e, s)| (e.to_string(), json!(r6(s)))).collect::<serde_json::Map<_, _>>(),
        });
        if let Some((nomes, quem, avisos)) = extra {
            saida["combinacoes"] = json!(nomes);
            saida["carregados"] = quem;
            saida["avisos"] = json!(avisos);
            saida["cargas"] = json!("majoradas, das combinações da análise; em `combinacao` de cada cordão, a que manda");
        }
        Ok(saida)
    }

    // ------------------------------------------------------------------ desenho 2D

    fn folha(&self) -> Result<&Folha, ErroApi> {
        self.folha.as_ref().ok_or_else(|| ErroApi::novo("sem_desenho", "nenhum desenho em edição: use detalhar (tudo de uma vez) ou criar_desenho"))
    }

    /// Origem do desenho: o arquivo pedido em `peca`, senão a peça aberta, senão a montagem.
    fn origem_do_desenho(&mut self, args: &Value) -> Result<Origem, ErroApi> {
        if let Some(a) = args["peca"].as_str() {
            let minusculo = a.to_ascii_lowercase();
            if minusculo.ends_with(".fkx") {
                let mut outra = Sessao::nova(self.pasta.clone(), Isolamento::Local);
                outra.abrir(&json!({ "arquivo": a }))?;
                return Origem::da_peca(&outra.calcular()?.doc);
            }
            let caminho = self.pasta.para_ler(a, &["fkp", "fka", "fkx"])?;
            return Ok(Origem::Arquivo(a.to_string(), caminho));
        }
        let montagem = args["montagem"].as_bool().unwrap_or(self.modelo.is_none() && self.montagem.is_some());
        if !montagem {
            return Origem::da_peca(&self.calcular()?.doc);
        }
        let raiz = self.pasta.raiz().to_path_buf();
        let mut asm = self.montagem_mut()?.asm.clone();
        // a cópia mora fora da pasta: os componentes vão pelo caminho inteiro
        for n in &mut asm.nodes {
            if let fenkra_montagem::NodeKind::Part { path } = &mut n.kind {
                *path = raiz.join(path.as_str()).to_string_lossy().into_owned();
            }
        }
        let t = desenho::Temporaria::nova()?;
        let p = t.0.join("montagem.fka");
        std::fs::write(&p, asm.to_json()).map_err(|e| ErroApi::novo("gravacao", e.to_string()))?;
        Ok(Origem::Copia(t, p))
    }

    fn criar_desenho(&mut self, args: &Value) -> Result<Value, ErroApi> {
        campos(args, &["peca", "montagem", "nome", "formato", "escala", "norma", "carimbo", "campos"])?;
        let origem = self.origem_do_desenho(args)?;
        let mut f = Folha::nova(origem, args, false)?;
        self.com_carimbo(&mut f, args)?;
        let r = json!({ "nome": f.pedido.nome, "proximo": "adicionar_vista (frente, superior, lateral, isometrica, corte, planificada)" });
        self.folha = Some(f);
        Ok(r)
    }

    /// `carimbo`: arquivo da pasta com o carimbo ou a folha que a pessoa já tem (B602).
    fn com_carimbo(&self, f: &mut Folha, args: &Value) -> Result<(), ErroApi> {
        if args["carimbo"].is_null() {
            return Ok(());
        }
        let caminho = self.pasta.para_ler(&texto(args, "carimbo")?, &["dxf", "dwg", fenkra_desenho::modelo_folha::EXTENSAO])?;
        f.pedido.modelo = Some(desenho::carimbo(&caminho)?);
        Ok(())
    }

    fn mudar_folha(&mut self, comando: &str, args: &Value) -> Result<Value, ErroApi> {
        let mut pedido = self.folha()?.pedido.clone();
        match comando {
            "adicionar_vista" => {
                campos(args, &["vista", "corte"])?;
                let v = desenho::vista(&texto(args, "vista")?, args["corte"].as_str())?;
                pedido.vistas.retain(|x| x.nome() != v.nome());
                pedido.vistas.push(v);
            }
            "cotar" => {
                campos(args, &["entre", "listar"])?;
                if args["listar"].as_bool() == Some(true) {
                    return self.folha()?.pontos();
                }
                // sem `entre`, as cotas gerais e de furos; com ele, só as pedidas
                if args["entre"].is_null() {
                    pedido.cotas = true;
                } else {
                    pedido.entre.extend(desenho::entre(&args["entre"])?);
                }
            }
            "anotar_solda" => {
                campos(args, &[])?;
                pedido.solda = true;
            }
            "balonar" => {
                campos(args, &[])?;
                pedido.baloes = true;
            }
            _ => {
                campos(args, &["tabela"])?;
                let t = desenho::tabela(&texto(args, "tabela")?)?;
                if !pedido.tabelas.contains(&t) {
                    pedido.tabelas.push(t);
                }
            }
        }
        let folha = self.folha.as_mut().expect("conferido acima");
        let anterior = std::mem::replace(&mut folha.pedido, pedido);
        // sem vista ainda não há o que montar
        if folha.pedido.vistas.is_empty() {
            return Ok(json!({ "proximo": "adicionar_vista" }));
        }
        folha.estado().inspect_err(|_| folha.pedido = anterior)
    }

    /// O atalho: folha, vistas, cotas, balões, solda, tabelas e, com `saida`, os arquivos.
    fn detalhar(&mut self, args: &Value) -> Result<Value, ErroApi> {
        campos(args, &["peca", "montagem", "saida", "sobrescrever", "nome", "formato", "escala", "norma", "vistas", "corte", "tabelas", "cotas", "solda", "baloes", "interromper", "cotas_em", "entre", "versao_dwg", "carimbo", "campos"])?;
        let versao = desenho::versao_dwg(&args["versao_dwg"])?;
        let origem = self.origem_do_desenho(args)?;
        let mut f = Folha::nova(origem, args, true)?;
        self.com_carimbo(&mut f, args)?;
        let sobrescrever = args["sobrescrever"].as_bool().unwrap_or(false);
        let saidas: Vec<String> = match &args["saida"] {
            Value::Null => vec![],
            Value::String(s) => vec![s.clone()],
            Value::Array(l) => l.iter().map(|x| x.as_str().map(str::to_string).ok_or_else(|| ErroApi::argumento("`saida` é um caminho ou uma lista de caminhos"))).collect::<Result<_, _>>()?,
            _ => return Err(ErroApi::argumento("`saida` é um caminho ou uma lista de caminhos")),
        };
        let mut resposta = None;
        for s in &saidas {
            resposta = Some(f.exportar(&self.pasta, s, sobrescrever, versao)?);
        }
        let mut r = match resposta {
            Some(r) => r,
            None => f.estado()?,
        };
        if saidas.len() > 1 {
            r["arquivos"] = json!(saidas);
        }
        self.folha = Some(f);
        Ok(r)
    }

    // ------------------------------------------------------------------ parâmetros

    fn parametros(&mut self) -> Result<Value, ErroApi> {
        let c = self.calcular()?;
        let lista: Vec<Value> = c.doc.params.iter().map(|p| {
            let grandeza = match p.unit {
                Unit::Comprimento => "comprimento",
                Unit::Angulo => "angulo",
                Unit::Numero => "numero",
            };
            json!({ "nome": p.name, "expressao": p.expr, "valor": c.r.params.get(&p.name).map(|v| r6(*v)), "grandeza": grandeza, "comentario": p.comment, "publicado": p.published })
        }).collect();
        Ok(json!({ "parametros": lista }))
    }

    fn definir_parametro(&mut self, args: &Value) -> Result<Value, ErroApi> {
        let nome = texto(args, "nome")?;
        let valor = expressao(args, "expressao")?;
        let grandeza: Grandeza = match &args["grandeza"] {
            Value::Null => Grandeza::Comprimento,
            g => serde_json::from_value(g.clone())
                .map_err(|_| ErroApi::argumento("`grandeza` é comprimento, angulo ou numero"))?,
        };
        let publicado = match &args["publicado"] {
            Value::Null => None,
            Value::Bool(b) => Some(*b),
            _ => return Err(ErroApi::argumento("`publicado` é true ou false")),
        };
        let novo = match self.modelo.clone() {
            Some(Modelo::Documento(mut d)) => {
                let mut antes = d.clone();
                let p = d
                    .params
                    .iter_mut()
                    .find(|p| p.name == nome)
                    .ok_or_else(|| {
                        ErroApi::argumento(format!("parâmetro '{nome}' não existe nesta peça"))
                    })?;
                if p.medido.is_some() {
                    return Err(ErroApi::argumento(format!(
                        "o parâmetro '{nome}' segue uma medida da peça: mude a peça ou solte-o da medida na tabela de parâmetros"
                    )));
                }
                p.expr = valor.clone();
                p.published = publicado.unwrap_or(p.published);
                // as referências que só tinham o ponto ganham a chave da peça de antes da mudança
                let promovidas = self.calcular()?.r.promoted.clone();
                fenkra_solidos::promocao::gravar_todas(&mut antes, &promovidas);
                d.eval_params()
                    .map_err(|e| ErroApi::novo("parametro", e.to_string()))?;
                arvore::seguir(&antes, &mut d, &mut self.cache);
                Modelo::Documento(d)
            }
            _ => {
                let mut peca = self.peca()?.clone();
                match peca.parametros.iter_mut().find(|p| p.nome == nome) {
                    Some(p) => {
                        p.expressao = valor.clone();
                        p.publicado = publicado.unwrap_or(p.publicado);
                    }
                    None => peca.parametros.push(Parametro {
                        nome: nome.clone(),
                        expressao: valor.clone(),
                        grandeza,
                        comentario: String::new(),
                        publicado: publicado.unwrap_or(false),
                    }),
                }
                let v = serde_json::to_value(arquivo_de(&peca))
                    .map_err(|e| ErroApi::novo("arvore", e.to_string()))?;
                // aba, bainha, filete e plano de face andam com a aresta ou a face deles
                let peca = self.seguir(&validar(&v)?)?;
                let doc = arvore::ler_peca_com(&peca, &mut self.cache)
                    .map_err(|e| ErroApi::novo("arvore", e.to_string()))?
                    .doc;
                doc.eval_params()
                    .map_err(|e| ErroApi::novo("parametro", e.to_string()))?;
                Modelo::Arvore(peca)
            }
        };
        self.trocar(novo);
        let refeitos = self.refazer_geradores()?;
        let c = self.calcular()?;
        let mut saida = json!({ "nome": nome, "expressao": valor, "valor": c.r.params.get(&nome).map(|v| r6(*v)) });
        if !refeitos.is_empty() {
            saida["refeitos"] = json!(refeitos);
        }
        Ok(saida)
    }

    // ------------------------------------------------------------------ árvore

    fn id_livre(peca: &Peca, base: &str) -> String {
        (1..)
            .map(|n| format!("{base}{n}"))
            .find(|id| {
                !peca.arvore.iter().any(|i| i.id == *id)
                    && !peca.referencias.iter().any(|r| r.id == *id)
            })
            .expect("sempre há número livre")
    }

    fn adicionar(
        &mut self,
        tipo: &str,
        base: &str,
        nome_padrao: &str,
        args: &Value,
    ) -> Result<Value, ErroApi> {
        let peca = self.peca()?;
        let mut comando = args.as_object().cloned().unwrap_or_default();
        let id = comando
            .remove("id")
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_else(|| Self::id_livre(peca, base));
        let nome = comando
            .remove("nome")
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_else(|| format!("{nome_padrao} {}", peca.arvore.len() + 1));
        comando.insert("tipo".into(), json!(tipo));
        if tipo == "membro" {
            crate::biblioteca::completar_membro(&mut comando)?;
        }
        let mut comando = Value::Object(comando);
        arvore::numeros_em_texto("comando", &mut comando);
        let mut v = serde_json::to_value(arquivo_de(peca))
            .map_err(|e| ErroApi::novo("arvore", e.to_string()))?;
        v["pecas"][0]["arvore"]
            .as_array_mut()
            .expect("a árvore é uma lista")
            .push(json!({ "id": id, "nome": nome, "comando": comando }));
        let nova = validar(&v)?;
        // recusa o que não monta (id de esboço errado, por exemplo) sem tocar no que já existe
        arvore::ler_peca_com(&nova, &mut self.cache).map_err(|e| ErroApi::novo("arvore", e.to_string()))?;
        self.trocar(Modelo::Arvore(nova));
        let c = self.calcular()?;
        let ultimo = c.doc.features.last();
        let mut saida = status_json(ultimo.and_then(|f| c.r.status.get(&f.id)));
        if let Some((f, Status::Error(m))) = ultimo.and_then(|f| c.r.status.get(&f.id).map(|s| (f, s))) {
            juntar(&mut saida, fenkra_solidos::erro_acionavel::diagnosticar(c.r.tipos_de_erro(&c.doc).get(&f.id).copied(), &f.name, m).json());
        }
        saida["id"] = json!(id);
        saida["volume"] = json!(r6(c.r.bodies.iter().map(|b| b.mass.volume).sum()));
        if tipo == "esboco" {
            if let Some(FeatureKind::Sketch(s)) = c.doc.features.last().map(|f| &f.kind) {
                let vars = c.doc.eval_params().unwrap_or_default();
                let rep = s.data.clone().solve(&vars, &[]);
                saida["graus_de_liberdade"] = json!(rep.dof);
                saida["convergiu"] = json!(rep.converged);
            }
        }
        Ok(saida)
    }

    /// Qualquer comando do formato da árvore pelo `tipo` (B420): revolução, casca, primitiva, padrão,
    /// espelho e o que o esquema ganhar depois. O esquema publicado valida o resto.
    fn adicionar_tipo(&mut self, args: &Value) -> Result<Value, ErroApi> {
        let tipo = texto(args, "tipo")?;
        if !tipos_do_esquema().contains(&tipo) {
            return Err(ErroApi::argumento(format!("tipo '{tipo}' não existe no formato da árvore; use {}", tipos_do_esquema().join(", "))));
        }
        let mut resto = args.clone();
        if let Some(o) = resto.as_object_mut() {
            o.remove("tipo");
        }
        let nome = rotulo_do_tipo(&tipo);
        self.adicionar(&tipo, &tipo, &nome, &resto)
    }

    /// Requisitos da peça (B418): os declarados nela e os que vierem em `requisitos`, um resultado
    /// por requisito. Não muda a peça.
    fn verificar(&mut self, args: &Value) -> Result<Value, ErroApi> {
        let extra: Vec<fenkra_core::requisitos::Requisito> = match &args["requisitos"] {
            Value::Null => vec![],
            v => serde_json::from_value(v.clone()).map_err(|e| ErroApi::argumento(format!("`requisitos`: {e}")))?,
        };
        let doc = self.calcular()?.doc.clone();
        let mut lista = doc.requisitos.clone();
        lista.extend(extra);
        if lista.is_empty() {
            return Err(ErroApi::argumento("a peça não declara requisitos; passe `requisitos` (massa, furos, folga, sem_interferencia, caixa, propagacao)"));
        }
        let res = fenkra_solidos::verificar::verificar(&doc, &lista);
        let falhas = res.iter().filter(|r| !r.ok).count();
        Ok(json!({
            "ok": falhas == 0,
            "falhas": falhas,
            "resultados": res.iter().map(|r| json!({ "nome": r.nome, "tipo": r.tipo, "ok": r.ok, "medido": r.medido, "detalhe": r.detalhe })).collect::<Vec<_>>(),
        }))
    }

    /// Faces ou arestas por lado, tipo e raio, devolvidas como pontos para filete, chanfro e casca.
    fn selecionar(&mut self, args: &Value) -> Result<Value, ErroApi> {
        let forma = self.forma()?;
        let t = topologia::analisar(&forma)?.json(&["faces", "arestas"], usize::MAX);
        crate::selecao::selecionar(&t, args)
    }

    /// A peça nova com as referências no lugar em que as arestas e faces da peça aberta foram parar.
    fn seguir(&mut self, nova: &Peca) -> Result<Peca, ErroApi> {
        let antiga = self.peca()?.clone();
        arvore::seguir_mudanca(&antiga, nova, &mut self.cache).map_err(|e| ErroApi::novo("arvore", e.to_string()))
    }

    /// Plano sobre a face plana que passa por `p`, com a origem ali: serve à aba inclinada, que não é
    /// paralela a nenhum plano da origem.
    fn plano_da_face(&mut self, args: &Value) -> Result<Value, ErroApi> {
        let ler = |v: &Value, nome: &str| serde_json::from_value::<[f64; 3]>(v.clone()).map_err(|_| ErroApi::argumento(format!("`{nome}` são três números")));
        let p = ler(&args["face"], "face")?;
        let forma = self.forma()?;
        let kernel = |e: fenkra_kernel::KernelError| ErroApi::novo("plano", e.0);
        let (q, _) = forma.surface_near(p).map_err(kernel)?;
        let longe = (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f64>().sqrt();
        if longe > 0.1 {
            return Err(ErroApi::argumento(format!("o ponto de `face` está a {longe:.2} mm da peça: use um ponto sobre a face (selecionar)")));
        }
        let topo = forma.topology().map_err(kernel)?;
        let face = forma.face_index(q, 0.1).map_err(kernel)?.and_then(|i| topo.faces.get(i)).ok_or_else(|| ErroApi::argumento("o ponto de `face` fica entre duas faces: use um ponto no meio dela"))?;
        if face.kind != 0 {
            return Err(ErroApi::argumento("a face escolhida não é plana"));
        }
        let (_, n) = forma.surface_near(q).map_err(kernel)?;
        let escalar = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        // eixo x: o pedido, ou o horizontal da face
        let x = match &args["x"] {
            Value::Null if n[2].abs() > 1. - 1e-6 => [1., 0., 0.],
            Value::Null => fenkra_kernel::cross([0., 0., 1.], n),
            v => ler(v, "x")?,
        };
        let fora = escalar(x, n);
        let x = [0, 1, 2].map(|i| x[i] - fora * n[i]);
        let l = escalar(x, x).sqrt();
        if l < 1e-6 {
            return Err(ErroApi::argumento("`x` não pode ser a normal da face"));
        }
        Ok(json!({ "tipo": "plano_de_face", "origem": q, "x": x.map(|c| c / l), "normal": n }))
    }

    fn criar_plano(&mut self, args: &Value) -> Result<Value, ErroApi> {
        campos(args, &["id", "nome", "base", "deslocamento", "angulo", "eixo", "face", "x"])?;
        let pronta = match (args["face"].is_null(), args["angulo"].is_null()) {
            (false, _) => Some(self.plano_da_face(args)?),
            (true, false) => Some(json!({ "tipo": "plano_angulo", "base": if args["base"].is_null() { json!("XY") } else { args["base"].clone() }, "eixo": args["eixo"], "angulo": expressao(args, "angulo")? })),
            _ => None,
        };
        let peca = self.peca()?;
        let id = args["id"]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| Self::id_livre(peca, "plano"));
        let nome = args["nome"]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| format!("Plano {}", peca.referencias.len() + 1));
        let base = if args["base"].is_null() {
            json!("XY")
        } else {
            args["base"].clone()
        };
        let mut v = serde_json::to_value(arquivo_de(peca))
            .map_err(|e| ErroApi::novo("arvore", e.to_string()))?;
        let definicao = match pronta {
            Some(d) => d,
            None => json!({ "tipo": "plano_deslocado", "base": base, "deslocamento": expressao(args, "deslocamento")? }),
        };
        let referencia = json!({ "id": id, "nome": nome, "definicao": definicao });
        match v["pecas"][0]["referencias"].as_array_mut() {
            Some(l) => l.push(referencia),
            None => v["pecas"][0]["referencias"] = json!([referencia]),
        }
        let nova = validar(&v)?;
        arvore::ler_peca_com(&nova, &mut self.cache).map_err(|e| ErroApi::novo("arvore", e.to_string()))?;
        self.trocar(Modelo::Arvore(nova));
        Ok(json!({ "id": id }))
    }

    /// Liga a chapa na peça ou muda os parâmetros dela (B420). Só os campos informados mudam; a
    /// primeira vez parte de 2 mm, raio 2 e fator K 0,44. `planificada` mostra a peça desdobrada.
    fn definir_chapa(&mut self, args: &Value) -> Result<Value, ErroApi> {
        let mut peca = self.peca()?.clone();
        let mut chapa = match &peca.chapa {
            Some(c) => serde_json::to_value(c).map_err(|e| ErroApi::novo("arvore", e.to_string()))?,
            None => json!({ "espessura": "2", "raio": "2", "fator_k": "0.44" }),
        };
        for (k, v) in args.as_object().into_iter().flatten() {
            chapa[k] = match v {
                Value::Number(n) if k != "planificada" => json!(n.to_string()),
                _ => v.clone(),
            };
        }
        peca.chapa = Some(serde_json::from_value(chapa.clone()).map_err(|e| ErroApi::argumento(format!("chapa: {e}")))?);
        let v = serde_json::to_value(arquivo_de(&peca)).map_err(|e| ErroApi::novo("arvore", e.to_string()))?;
        let nova = self.seguir(&validar(&v)?)?;
        arvore::ler_peca_com(&nova, &mut self.cache).map_err(|e| ErroApi::novo("arvore", e.to_string()))?;
        let chapa = serde_json::to_value(&nova.chapa).unwrap_or_default();
        self.trocar(Modelo::Arvore(nova));
        let r = self.recalcular()?;
        Ok(json!({ "chapa": chapa, "status": r["status"], "volume": r["volume"], "caixa": r["caixa"] }))
    }

    fn desfazer(&mut self) -> Result<Value, ErroApi> {
        let anterior = self
            .historico
            .pop()
            .ok_or_else(|| ErroApi::novo("sem_historico", "nada para desfazer"))?;
        (self.modelo, self.montagem) = anterior;
        self.calculado = None;
        let mut v = json!({ "itens": self.modelo.as_ref().map_or(0, |m| if let Modelo::Arvore(p) = m { p.arvore.len() } else { 0 }) });
        if let Some(m) = &self.montagem {
            v["componentes"] = json!(m.asm.nodes.len());
            v["restricoes"] = json!(m.asm.mates.len());
        }
        Ok(v)
    }

    // ------------------------------------------------------------------ montagem

    fn montagem_mut(&mut self) -> Result<&mut Montagem, ErroApi> {
        self.montagem.as_mut().ok_or_else(|| ErroApi::novo("sem_montagem", "nenhuma montagem em edição; use `nova_montagem`"))
    }

    /// Guarda a montagem atual no histórico antes de mudar: `desfazer` volta peça e montagem juntas.
    fn guardar_montagem(&mut self) -> Result<Montagem, ErroApi> {
        let m = self.montagem_mut()?.clone();
        self.historico.push((self.modelo.clone(), Some(m.clone())));
        Ok(m)
    }

    fn nova_montagem(&mut self, args: &Value) -> Result<Value, ErroApi> {
        let nome = args["nome"].as_str().unwrap_or("Montagem").to_string();
        self.historico.push((self.modelo.clone(), self.montagem.take()));
        self.montagem = Some(Montagem::nova(&nome));
        Ok(json!({ "nome": nome }))
    }

    fn inserir_componente(&mut self, args: &Value) -> Result<Value, ErroApi> {
        let arquivo = texto(args, "arquivo")?;
        // a montagem gravada aponta para o arquivo, e o aplicativo abre componente em .fkp
        if !arquivo.to_ascii_lowercase().ends_with(".fkp") {
            return Err(ErroApi::novo("formato", "componente é uma peça .fkp da pasta do projeto: grave a peça com salvar_peca em .fkp antes de inserir"));
        }
        let mut m = self.guardar_montagem()?;
        // lida de novo a cada inserção: a peça pode ter sido regravada desde a última
        let forma = self.forma_do_arquivo(&arquivo).inspect_err(|_| {
            self.historico.pop();
        })?;
        self.formas.0.insert(arquivo.clone(), forma);
        let r = m.inserir(args, &arquivo).inspect_err(|_| {
            self.historico.pop();
        })?;
        self.montagem = Some(m);
        Ok(r)
    }

    /// Peça normalizada da biblioteca (B420): gera o fixador pela norma, grava o `.fkp` na pasta e, com
    /// montagem em edição, insere como componente. O arquivo que já existe com a mesma peça é reusado
    /// (é o que acontece ao refazer o registro); com outra peça no nome, é recusado.
    fn inserir_da_biblioteca(&mut self, args: &Value) -> Result<Value, ErroApi> {
        let familia = texto(args, "familia")?;
        let tamanho = texto(args, "tamanho")?;
        let comprimento = match &args["comprimento"] {
            Value::Null => None,
            v => Some(v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().replace(',', ".").parse().ok())).ok_or_else(|| ErroApi::argumento("`comprimento` é um número em mm"))?),
        };
        let doc = fenkra_solidos::fixadores::fixador_documento(&familia, &tamanho, comprimento)
            .map_err(|e| ErroApi::novo("biblioteca", format!("{e}; consulte consultar_biblioteca")))?;
        let arquivo = match args["arquivo"].as_str() {
            Some(a) => a.to_string(),
            None => format!("{}.fkp", nome_de_arquivo(&doc.name)),
        };
        if !arquivo.to_ascii_lowercase().ends_with(".fkp") {
            return Err(ErroApi::novo("formato", "a peça da biblioteca grava em .fkp, que a montagem abre"));
        }
        let existe = self.pasta.para_ler(&arquivo, &LEITURA_PECA).is_ok_and(|p| p.is_file());
        let gerado = if existe {
            let lida = Document::from_json(&self.pasta.ler_texto(&arquivo, &LEITURA_PECA)?)
                .map_err(|e| ErroApi::novo("leitura", format!("'{arquivo}': {e}")))?;
            if lida.name != doc.name {
                return Err(ErroApi::novo("ja_existe", format!("'{arquivo}' já existe com outra peça ({}); informe outro `arquivo`", lida.name)));
            }
            false
        } else {
            let conteudo = doc.to_json();
            self.pasta.gravar(&arquivo, &LEITURA_PECA, false, |p| std::fs::write(p, &conteudo).map_err(|e| ErroApi::novo("gravacao", e.to_string())))?;
            true
        };
        let mut saida = json!({ "arquivo": arquivo, "peca": doc.name, "gerado": gerado });
        if self.montagem.is_some() {
            let mut ins = args.clone();
            if let Some(o) = ins.as_object_mut() {
                for k in ["familia", "tamanho", "comprimento"] {
                    o.remove(k);
                }
                o.insert("arquivo".into(), json!(arquivo));
                o.entry("nome").or_insert_with(|| json!(doc.name));
            }
            saida["componente"] = self.inserir_componente(&ins)?;
        } else {
            saida["uso"] = json!("sem montagem em edição: a peça só foi gravada; use nova_montagem e chame de novo, ou inserir_componente com este arquivo");
        }
        Ok(saida)
    }

    /// Roda uma mudança na montagem; se falhar, nada muda e o histórico não cresce.
    fn mudar_montagem(&mut self, f: impl FnOnce(&mut Montagem, &Formas) -> Result<Value, ErroApi>) -> Result<Value, ErroApi> {
        let mut m = self.guardar_montagem()?;
        match f(&mut m, &self.formas) {
            Ok(v) => {
                self.montagem = Some(m);
                Ok(v)
            }
            Err(e) => {
                self.historico.pop();
                Err(e)
            }
        }
    }

    fn salvar_montagem(&mut self, args: &Value) -> Result<Value, ErroApi> {
        let arquivo = texto(args, "arquivo")?;
        let sobrescrever = args["sobrescrever"].as_bool().unwrap_or(false);
        let raiz = self.pasta.raiz().to_path_buf();
        let m = self.montagem_mut()?;
        let mut asm = m.asm.clone();
        asm.assign_items(Some(&raiz));
        let (conteudo, fora) = if arquivo.to_ascii_lowercase().ends_with(".fkx") {
            // o formato aberto leva componentes e posições; restrições ficam listadas em `fora`
            let a = arvore::exportar_montagem(&asm, &raiz)?;
            let fora = a.fora.clone();
            (serde_json::to_string_pretty(&a).map_err(|e| ErroApi::novo("gravacao", e.to_string()))?, fora)
        } else {
            (asm.to_json(), vec![])
        };
        self.pasta.gravar(&arquivo, &["fka", "fkx"], sobrescrever, |p| std::fs::write(p, &conteudo).map_err(|e| ErroApi::novo("gravacao", e.to_string())))?;
        Ok(json!({ "arquivo": arquivo, "fora": fora }))
    }

    // ------------------------------------------------------------------ estrutural

    /// Lista de corte dos membros estruturais (B420): um item por perfil, comprimento e cortes de
    /// ponta iguais, com quantidade, barras de matéria-prima e o ângulo de cada ponta.
    fn lista_de_corte(&mut self) -> Result<Value, ErroApi> {
        let mut t = std::time::Instant::now();
        let mut tempos = serde_json::Map::new();
        let mut marcar = |etapa: &str, t: &mut std::time::Instant| {
            tempos.insert(etapa.into(), json!(r6(t.elapsed().as_secs_f64())));
            *t = std::time::Instant::now();
        };
        let doc = self.calcular()?.doc.clone();
        marcar("calculo_da_peca", &mut t);
        let _memoria = self.cache.semear_estrutura(&doc);
        let linhas = fenkra_solidos::linhas_de_corte(&doc);
        marcar("linhas_de_corte", &mut t);
        if linhas.is_empty() {
            return Err(ErroApi::novo("sem_membros", "a peça não tem membro estrutural; crie com criar_membro"));
        }
        let total: f64 = linhas.iter().map(|l| l.length * l.count as f64).sum();
        let lista: Vec<Value> = linhas
            .iter()
            .map(|l| {
                json!({
                    "item": l.item, "designacao": l.designation.trim(), "comprimento": r6(l.length), "quantidade": l.count,
                    "barras_por_peca": l.bars, "material": l.material,
                    "angulo_ponta1": l.angle1.map(r6), "angulo_ponta2": l.angle2.map(r6), "ponta_longa": r6(l.long),
                })
            })
            .collect();
        // o que o sólido de cada item mede ao longo da barra, na numeração do NC1: serve para conferir
        let trechos = estrutural::caixas_dos_membros(&doc, &self.cache);
        marcar("caixas_dos_trechos", &mut t);
        let solidos: Vec<Value> = fenkra_solidos::structural_groups(&doc)
            .iter()
            .filter_map(|g| {
                let membro = g.signature.kind == fenkra_solidos::StructItem::Member;
                let (lo, hi) = g.shape.bbox()?;
                let nome = doc.name_of(g.members.first()?.feature);
                Some(json!({ "item": g.item, "membro": membro, "nome": nome, "perfil": g.name.trim(), "comprimento": r6(hi[2] - lo[2]), "quantidade": g.members.len(), "volume": r6(g.shape.mass().volume) }))
            })
            .collect();
        marcar("grupos", &mut t);
        Ok(json!({ "linhas": lista, "pecas": linhas.iter().map(|l| l.count).sum::<usize>(), "comprimento_total": r6(total), "solidos": solidos, "trechos": trechos, "tempos_s": tempos }))
    }

    // ------------------------------------------------------------------ cálculo e medidas

    fn recalcular(&mut self) -> Result<Value, ErroApi> {
        let ids: Vec<String> = match &self.modelo {
            Some(Modelo::Arvore(p)) => p.arvore.iter().map(|i| i.id.clone()).collect(),
            _ => vec![],
        };
        let c = self.calcular()?;
        let mut erro = c.r.param_error.is_some();
        let vars = c.doc.eval_params().unwrap_or_default();
        let tipos = c.r.tipos_de_erro(&c.doc);
        let itens: Vec<Value> = c
            .doc
            .features
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let s = c.r.status.get(&f.id);
                erro |= matches!(s, Some(Status::Error(_)));
                let mut j = status_json(s);
                if let Some(Status::Error(m)) = s {
                    juntar(&mut j, fenkra_solidos::erro_acionavel::diagnosticar(tipos.get(&f.id).copied(), &f.name, m).json());
                }
                j["id"] = json!(ids.get(i).cloned().unwrap_or_else(|| f.id.0.to_string()));
                j["nome"] = json!(f.name);
                if let FeatureKind::Sketch(k) = &f.kind {
                    j["graus_de_liberdade"] = json!(k.data.clone().solve(&vars, &[]).dof);
                }
                j
            })
            .collect();
        let volume: f64 = c.r.bodies.iter().map(|b| b.mass.volume).sum();
        let area: f64 = c.r.bodies.iter().map(|b| b.mass.area).sum();
        let faces: u32 = c.r.bodies.iter().map(|b| b.faces).sum();
        let mut saida = json!({ "status": if erro { "erro" } else { "ok" }, "itens": itens, "corpos": c.r.bodies.len(), "volume": r6(volume), "area": r6(area), "faces": faces });
        if let Some(m) = &c.r.param_error {
            saida["erro_de_parametro"] = json!(m);
        }
        if let Some((lo, hi)) = c.forma.as_ref().and_then(|s| s.bbox()) {
            saida["caixa"] = json!({ "min": r6v(lo), "max": r6v(hi) });
        }
        Ok(saida)
    }

    fn medir(&mut self) -> Result<Value, ErroApi> {
        let forma = self.forma()?;
        let resumo = topologia::analisar(&forma)?;
        Ok(resumo.json(&["caixa", "massa"], 0))
    }

    /// `ver` (B417): a imagem da peça, por vista, com corte e zoom. Sem `saida`, a imagem volta em
    /// `imagem_base64` (é o que o MCP entrega ao agente como imagem); com `saida`, grava o PNG.
    fn ver(&mut self, args: &Value) -> Result<Value, ErroApi> {
        let pedido = crate::ver::pedido_do_json(args).map_err(ErroApi::argumento)?;
        let montagem = args["montagem"].as_bool().unwrap_or(self.modelo.is_none() && self.montagem.is_some());
        let forma = if montagem { self.forma_da_montagem()?.1 } else { self.forma()? };
        let (lo, hi) = forma.bbox().ok_or_else(|| ErroApi::novo("sem_solido", "a peça ainda não tem sólido"))?;
        let diag = ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2) + (hi[2] - lo[2]).powi(2)).sqrt();
        let malha = forma.mesh_angle((diag * 0.0015).max(0.005), 0.3)?;
        let m = crate::ver::Malha { posicoes: &malha.positions, normais: &malha.normals, indices: &malha.indices, arestas: &malha.edges };
        let imagem = crate::ver::renderizar(&m, &pedido);
        let bytes = crate::ver::png(&imagem).map_err(|e| ErroApi::novo("gravacao", e))?;
        let mut saida = crate::ver::descricao(&pedido, &imagem);
        saida["caixa"] = json!({ "min": r6v(lo), "max": r6v(hi) });
        if let Some(c) = pedido.corte {
            let (a, b) = (lo[c.eixo], hi[c.eixo]);
            if c.posicao <= a || c.posicao >= b {
                saida["aviso"] = json!(format!("o plano do corte ({} mm) fica fora da peça, que vai de {} a {} mm nesse eixo", c.posicao, r6(a), r6(b)));
            }
        }
        match args["saida"].as_str() {
            Some(arq) => {
                let sobrescrever = args["sobrescrever"].as_bool().unwrap_or(false);
                self.pasta.gravar(arq, &["png"], sobrescrever, |p| std::fs::write(p, &bytes).map_err(|e| ErroApi::novo("gravacao", e.to_string())))?;
                saida["arquivo"] = json!(arq);
            }
            None => {
                use base64::Engine;
                saida["imagem_base64"] = json!(base64::engine::general_purpose::STANDARD.encode(&bytes));
                saida["tipo"] = json!("image/png");
            }
        }
        Ok(saida)
    }

    fn relatorio(&mut self) -> Result<Value, ErroApi> {
        let mut r = self.recalcular()?;
        r["comparacao"] = self.ultima_comparacao.clone().unwrap_or(Value::Null);
        r["registro"] = self.registro_json()["arquivo"].clone();
        Ok(r)
    }

    /// Roda no filho, levando a peça atual se houver.
    fn no_filho(
        &mut self,
        programa: PathBuf,
        comando: &str,
        args: &Value,
    ) -> Result<Value, ErroApi> {
        let mut pedido = json!({ "comando": comando, "args": args, "pasta": self.pasta.raiz().to_string_lossy() });
        match &self.modelo {
            Some(Modelo::Arvore(p)) => {
                pedido["peca"] = json!(serde_json::to_string(&arquivo_de(p))
                    .map_err(|e| ErroApi::novo("arvore", e.to_string()))?)
            }
            Some(Modelo::Documento(d)) => pedido["documento"] = json!(d.to_json()),
            None => {}
        }
        filho::rodar(&programa, pedido, filho::LIMITE)
    }

    /// Forma de um arquivo da pasta: STEP direto, peça pelo cálculo.
    fn forma_do_arquivo(&self, arquivo: &str) -> Result<Shape, ErroApi> {
        let caminho = self.pasta.para_ler(arquivo, &LEITURA_ALVO)?;
        let minusculo = arquivo.to_ascii_lowercase();
        if minusculo.ends_with(".step") || minusculo.ends_with(".stp") {
            let texto = caminho
                .to_str()
                .ok_or_else(|| ErroApi::novo("leitura", "caminho com caracteres inválidos"))?;
            return Ok(Shape::import_step(texto)?);
        }
        let mut outra = Sessao::nova(self.pasta.clone(), Isolamento::Local);
        outra.abrir(&json!({ "arquivo": arquivo }))?;
        outra.forma()
    }

    /// Conjunto de parafusos ou rebites nos furos da montagem (B678); com um `id` que já existe, troca o que veio.
    fn criar_prendedores(&mut self, args: &Value) -> Result<Value, ErroApi> {
        campos(args, crate::montagem::prendedores::CRIAR)?;
        let raiz = self.pasta.raiz().to_path_buf();
        let v = self.mudar_montagem(|m, _| m.criar_prendedores(&raiz, args))?;
        let novas: Vec<String> = self
            .montagem
            .iter()
            .flat_map(|m| &m.asm.nodes)
            .filter_map(|n| if let fenkra_montagem::NodeKind::Part { path } = &n.kind { Some(path.clone()) } else { None })
            .filter(|p| !self.formas.0.contains_key(p))
            .collect();
        for arquivo in novas {
            let forma = self.forma_do_arquivo(&arquivo)?;
            self.formas.0.insert(arquivo, forma);
        }
        Ok(v)
    }

    /// Força em cada prendedor da montagem e se ele aguenta (B678).
    fn verificar_prendedores(&mut self, args: &Value) -> Result<Value, ErroApi> {
        campos(args, crate::montagem::prendedores::VERIFICAR)?;
        let raiz = self.pasta.raiz().to_path_buf();
        self.montagem_mut()?.verificar_prendedores(&raiz, args)
    }

    /// Mecanismo de quatro ou cinco barras (B674): `estudar` só lê; `criar` grava as peças e põe a montagem
    /// em edição.
    fn quatro_barras(&mut self, args: &Value) -> Result<Value, ErroApi> {
        use crate::montagem::barras;
        campos(args, barras::CAMPOS)?;
        let sobrescrever = args["sobrescrever"].as_bool().unwrap_or(false);
        match args["acao"].as_str() {
            None | Some("estudar") => {
                let (mut v, pagina) = barras::estudar(args)?;
                if let Some(arquivo) = args["relatorio"].as_str() {
                    v["relatorio"] = json!(self.pasta.gravar(arquivo, &["html"], sobrescrever, |p| std::fs::write(p, &pagina).map_err(|e| ErroApi::novo("gravacao", e.to_string())))?);
                }
                return Ok(v);
            }
            Some("criar") => {}
            Some(a) => return Err(ErroApi::argumento(format!("`acao` '{a}' não existe; use estudar ou criar"))),
        }
        if !args["relatorio"].is_null() {
            return Err(ErroApi::argumento("`relatorio` é do estudo: chame antes com `acao` estudar"));
        }
        let (f, mut v) = barras::criar(args)?;
        // confere todos antes de gravar o primeiro: nome ocupado não deixa meia montagem na pasta
        let mut gravar = vec![];
        for (arquivo, doc) in &f.pecas {
            let existe = self.pasta.para_ler(arquivo, &LEITURA_PECA).is_ok_and(|p| p.is_file());
            if existe && !sobrescrever {
                let mut lida = Document::from_json(&self.pasta.ler_texto(arquivo, &LEITURA_PECA)?).map_err(|e| ErroApi::novo("leitura", format!("'{arquivo}': {e}")))?;
                // é o que acontece ao refazer o registro: a mesma peça é reusada
                lida.uid = doc.uid.clone();
                if lida.to_json() != doc.to_json() {
                    return Err(ErroApi::novo("ja_existe", format!("'{arquivo}' já existe com outra peça; use `sobrescrever`, ou um `prefixo` para os arquivos")));
                }
            } else {
                gravar.push((arquivo, doc.to_json()));
            }
        }
        for (arquivo, texto) in gravar {
            self.pasta.gravar(arquivo, &LEITURA_PECA, sobrescrever, |p| std::fs::write(p, &texto).map_err(|e| ErroApi::novo("gravacao", e.to_string())))?;
        }
        for (arquivo, _) in &f.pecas {
            let forma = self.forma_do_arquivo(arquivo)?;
            self.formas.0.insert(arquivo.clone(), forma);
        }
        let m = Montagem::de_barras(&f);
        v["arquivos"] = json!(f.pecas.iter().map(|p| &p.0).collect::<Vec<_>>());
        v["componentes"] = json!(f.componentes.iter().map(|c| c.0).collect::<Vec<_>>());
        v["juntas"] = json!(f.juntas.iter().map(|j| j.0).collect::<Vec<_>>());
        v["solucao"] = crate::montagem::relatorio_solucao(&m, &fenkra_montagem::solve::solve(&mut m.asm.clone()));
        self.historico.push((self.modelo.clone(), self.montagem.take()));
        self.montagem = Some(m);
        Ok(v)
    }

    /// Simula o mecanismo e calcula a tensão em uma peça dele; com `arquivo`, grava a peça pintada em PLY.
    /// Uma pessoa usando o projeto (B676): o manequim com a animação entra na montagem em edição.
    fn simular_pessoa(&mut self, args: &Value) -> Result<Value, ErroApi> {
        campos(args, crate::montagem::pessoa::CAMPOS)?;
        let pasta = self.pasta.clone();
        let sobrescrever = args["sobrescrever"].as_bool().unwrap_or(false);
        self.mudar_montagem(|m, _| {
            m.simular_pessoa(pasta.raiz(), args, |pagina| match &args["relatorio"] {
                Value::Null => Ok(None),
                Value::String(arquivo) => pasta.gravar(arquivo, &["html"], sobrescrever, |p| std::fs::write(p, pagina).map_err(|e| ErroApi::novo("gravacao", e.to_string()))).map(Some),
                _ => Err(ErroApi::argumento("`relatorio` é o caminho de um arquivo .html")),
            })
        })
    }

    fn tensao_no_mecanismo(&mut self, args: &Value) -> Result<Value, ErroApi> {
        campos(args, &["componente", "elemento", "elementos", "arquivo", "sobrescrever", "duracao", "quadros", "passo", "gravidade", "comandos", "esforcos", "forcas", "atritos", "contatos", "inicio"])?;
        let Some(m) = &self.montagem else {
            return Err(ErroApi::novo("sem_montagem", "nenhuma montagem em edição; use `nova_montagem`"));
        };
        let doc = |arq: &str| Document::from_json(&self.pasta.ler_texto(arq, &LEITURA_PECA)?).map_err(|e| ErroApi::novo("leitura", format!("'{arq}': {e}")));
        let (mut v, casos) = m.tensao_no_mecanismo(&self.formas, doc, args)?;
        if let Some(arq) = args["arquivo"].as_str() {
            let base = arq.strip_suffix(".ply").ok_or_else(|| ErroApi::argumento("`arquivo` termina em .ply"))?;
            for (i, c) in casos.iter().enumerate() {
                let nome = if i == 0 { arq.to_string() } else { format!("{base}_{}.ply", i + 1) };
                let g = self.pasta.gravar(&nome, &["ply"], args["sobrescrever"].as_bool().unwrap_or(false), |p| std::fs::write(p, crate::montagem::ply(&c.resultado)).map_err(|e| ErroApi::novo("gravacao", e.to_string())))?;
                v["casos"][i]["arquivo"] = json!(g);
            }
        }
        Ok(v)
    }

    fn topologia(&mut self, args: &Value) -> Result<Value, ErroApi> {
        if let (Isolamento::Processo(p), false) = (&self.isolamento, args["arquivo"].is_null()) {
            return self.no_filho(p.clone(), "topologia", args);
        }
        let secoes: Vec<String> = match &args["secoes"] {
            Value::Null => topologia::SECOES.iter().map(|s| s.to_string()).collect(),
            Value::Array(l) => l
                .iter()
                .map(|s| {
                    s.as_str()
                        .map(str::to_string)
                        .ok_or_else(|| ErroApi::argumento("`secoes` é uma lista de textos"))
                })
                .collect::<Result<_, _>>()?,
            _ => return Err(ErroApi::argumento("`secoes` é uma lista de textos")),
        };
        if let Some(s) = secoes
            .iter()
            .find(|s| !topologia::SECOES.contains(&s.as_str()))
        {
            return Err(ErroApi::argumento(format!(
                "seção desconhecida: '{s}'; use {}",
                topologia::SECOES.join(", ")
            )));
        }
        let forma = match args["arquivo"].as_str() {
            Some(a) => self.forma_do_arquivo(a)?,
            None => self.forma()?,
        };
        let limite = args["limite"]
            .as_u64()
            .map_or(topologia::LIMITE_PADRAO, |n| n as usize);
        let referencias: Vec<&str> = secoes.iter().map(String::as_str).collect();
        Ok(topologia::analisar(&forma)?.json(&referencias, limite))
    }

    fn features(&mut self, args: &Value) -> Result<Value, ErroApi> {
        if let (Isolamento::Processo(p), false) = (&self.isolamento, args["arquivo"].is_null()) {
            return self.no_filho(p.clone(), "features", args);
        }
        let forma = match args["arquivo"].as_str() {
            Some(a) => self.forma_do_arquivo(a)?,
            None => self.forma()?,
        };
        Ok(crate::features::features(&forma))
    }

    fn comparar(&mut self, args: &Value) -> Result<Value, ErroApi> {
        let t = Tolerancias::de_json(&args["tolerancias"])?;
        if let Isolamento::Processo(p) = &self.isolamento {
            let r = self.no_filho(p.clone(), "comparar", args)?;
            self.ultima_comparacao = Some(r.clone());
            return Ok(r);
        }
        let arquivo_alvo = texto(args, "alvo")?;
        let alvo: Resumo = topologia::analisar(&self.forma_do_arquivo(&arquivo_alvo)?)?;
        let forma = match args["arquivo"].as_str() {
            Some(a) => self.forma_do_arquivo(a)?,
            None => self.forma()?,
        };
        let mut r = checador::comparar(&alvo, &topologia::analisar(&forma)?, &t);
        // B214: alvo que é um documento do Fenkra (não STEP) também é comparado pela árvore, com o
        // mesmo comparador do histórico de versões: diz qual feature, parâmetro ou propriedade divergiu
        if let Some(arvore) = self.comparar_arvores(&arquivo_alvo, args["arquivo"].as_str())? {
            r["arvore"] = arvore;
        }
        self.ultima_comparacao = Some(r.clone());
        Ok(r)
    }

    /// Diff por feature entre o documento alvo e o montado (B214). `None` quando o alvo é STEP: aí só
    /// há geometria para comparar.
    fn comparar_arvores(&mut self, alvo: &str, arquivo: Option<&str>) -> Result<Option<Value>, ErroApi> {
        let m = alvo.to_ascii_lowercase();
        if m.ends_with(".step") || m.ends_with(".stp") {
            return Ok(None);
        }
        let doc_de = |a: &str| -> Result<Document, ErroApi> {
            let mut s = Sessao::nova(self.pasta.clone(), Isolamento::Local);
            s.abrir(&json!({ "arquivo": a }))?;
            Ok(s.calcular()?.doc.clone())
        };
        let doc_alvo = doc_de(alvo)?;
        let doc_modelo = match arquivo {
            Some(a) => doc_de(a)?,
            None => self.calcular()?.doc.clone(),
        };
        let c = fenkra_project::comparacao::comparar_documentos(&doc_alvo, &doc_modelo);
        let itens: Vec<Value> = c
            .como_conferencia()
            .into_iter()
            .map(|i| json!({ "chave": i.chave, "rotulo": i.rotulo, "ok": i.estado == fenkra_project::estados::EstadoItem::Ok, "detalhe": i.detalhe }))
            .collect();
        Ok(Some(json!({ "igual": c.e_igual(), "itens": itens })))
    }

    /// Refaz um registro nesta sessão. Só os comandos que mudam o modelo são aceitos: o arquivo é dado,
    /// e um registro alterado à mão não ganha nenhum poder além do que um agente já tem.
    fn reproduzir(&mut self, args: &Value) -> Result<Value, ErroApi> {
        let arquivo = texto(args, "arquivo")?;
        let linhas = ler_comandos(&self.pasta.ler_texto(&arquivo, &["jsonl"])?)?;
        if let Some((c, _)) = linhas
            .iter()
            .find(|(c, _)| !COMANDOS_DE_MODELO.contains(&c.as_str()))
        {
            return Err(ErroApi::novo(
                "formato",
                format!("o registro traz '{c}', que não é comando de modelo"),
            ));
        }
        for (comando, a) in &linhas {
            self.executar(comando, a)?;
        }
        Ok(json!({ "comandos": linhas.len() }))
    }
}

/// Nome de arquivo a partir do nome da peça: minúsculas, letras, números e hífen.
fn nome_de_arquivo(nome: &str) -> String {
    let mut s = String::new();
    for c in nome.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() || c == '.' {
            s.push(c);
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    let s = s.trim_end_matches('-').replace('.', "_");
    if s.is_empty() { "peca-da-biblioteca".into() } else { s }
}

/// Campo desconhecido é erro: um nome digitado errado seria ignorado calado.
fn campos(args: &Value, aceitos: &[&str]) -> Result<(), ErroApi> {
    match args.as_object().and_then(|o| o.keys().find(|k| !aceitos.contains(&k.as_str()))) {
        Some(k) => Err(ErroApi::argumento(format!("campo '{k}' não existe neste comando; aceitos: {}", if aceitos.is_empty() { "nenhum".to_string() } else { aceitos.join(", ") }))),
        None => Ok(()),
    }
}

fn com_padrao(args: &Value, chave: &str, padrao: Value) -> Value {
    let mut v = args.clone();
    if v[chave].is_null() {
        v[chave] = padrao;
    }
    v
}

/// Os `tipo` de comando que o esquema publicado da árvore aceita, na ordem do esquema.
pub fn tipos_do_esquema() -> Vec<String> {
    let e: Value = serde_json::from_str(arvore::ESQUEMA).unwrap_or_default();
    e["$defs"]["comando"]["oneOf"]
        .as_array()
        .map(|l| {
            l.iter()
                .map(|v| match v["$ref"].as_str() {
                    Some(r) => e["$defs"][r.trim_start_matches("#/$defs/")]["properties"]["tipo"]["const"].clone(),
                    None => v["properties"]["tipo"]["const"].clone(),
                })
                .filter_map(|t| t.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Nome do item na árvore quando o pedido não traz um: "casca" vira "Casca".
fn rotulo_do_tipo(tipo: &str) -> String {
    match tipo {
        "revolucao" => "Revolução".into(),
        "padrao" => "Padrão".into(),
        "ligacao" => "Ligação".into(),
        "parede_chapa" => "Parede".into(),
        "placa_extremidade" => "Placa".into(),
        "reforco" => "Reforço".into(),
        "esboco" => "Esboço".into(),
        "extrusao" => "Extrusão".into(),
        "transicao" => "Transição".into(),
        _ => {
            let mut c = tipo.chars();
            c.next().map(|p| p.to_uppercase().chain(c).collect()).unwrap_or_default()
        }
    }
}

/// Junta rebitada em cisalhamento com a carga dada pela pessoa (`fenkra_solidos::st_rebites`).
fn verificar_rebites(args: &Value) -> Result<Value, ErroApi> {
    use fenkra_solidos::{biblioteca, st_rebites as rb, st_verifica_solda::Estado};
    campos(args, &["familia", "tamanho", "rebite", "chapa", "espessura", "planos", "quantidade", "borda", "passo", "na_fila", "carga", "tracao"])?;
    let texto = |k: &str, p: &str| -> Result<String, ErroApi> {
        match &args[k] {
            Value::Null if !p.is_empty() => Ok(p.to_string()),
            v => v.as_str().map(str::to_string).ok_or_else(|| ErroApi::argumento(format!("`{k}` é obrigatório (texto)"))),
        }
    };
    let num = |k: &str, p: Option<f64>| -> Result<f64, ErroApi> {
        match &args[k] {
            Value::Null => p.ok_or_else(|| ErroApi::argumento(format!("`{k}` é obrigatório (número)"))),
            v => v.as_f64().ok_or_else(|| ErroApi::argumento(format!("`{k}` precisa ser um número"))),
        }
    };
    let (familia, tamanho) = (texto("familia", "an470")?, texto("tamanho", "")?);
    if !["an470", "an426"].contains(&familia.as_str()) {
        return Err(ErroApi::argumento("`familia` é an470 (cabeça universal) ou an426 (escareada)"));
    }
    let t = biblioteca::familia(&familia).and_then(|f| f.tamanhos.iter().find(|t| t.designacao.eq_ignore_ascii_case(&tamanho))).ok_or_else(|| ErroApi::argumento(format!("`{tamanho}` não é um tamanho da família {familia}")))?;
    let d = t.diametro_nominal().ok_or_else(|| ErroApi::argumento("rebite sem diâmetro"))?;
    let j = rb::Junta {
        d,
        rebite: texto("rebite", "2117")?,
        chapa: texto("chapa", "")?,
        t: num("espessura", None)?,
        planos: num("planos", Some(1.))? as u8,
        n: num("quantidade", None)? as usize,
        borda: num("borda", None)?,
        passo: num("passo", None)?,
        na_fila: num("na_fila", Some(0.))? as usize,
        cabeca_escareada: if familia == "an426" { t.valor("dk") } else { None },
        carga: num("carga", None)?,
        tracao: num("tracao", Some(0.))?,
    };
    let v = rb::verificar(&j);
    let (estado, motivo) = match &v.estado {
        Estado::Verificada => ("verificada", None),
        Estado::Reprovada => ("reprovada", None),
        Estado::NaoVerificada(m) => ("nao_verificada", Some(m.clone())),
    };
    Ok(json!({
        "estado": estado, "motivo": motivo, "aproveitamento": v.aproveitamento.map(r6), "manda": v.manda, "contas": v.contas,
        "liga_rebite": j.rebite, "carga_ultima_fator": rb::FATOR_ULTIMO,
        "fonte": "T.O. 1-1A-9 (valores nominais de chapa); carga repartida por igual, sem excentricidade",
        "aviso": "pré-dimensionamento: quem aprova é o engenheiro",
    }))
}
