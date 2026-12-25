// SPDX-License-Identifier: LGPL-2.1-or-later
//! Desenho 2D pela sessão: `detalhar` faz tudo de uma vez; `criar_desenho`, `adicionar_vista`,
//! `cotar`, `anotar_solda`, `balonar` e `adicionar_tabela` montam o mesmo pedido em passos. A folha
//! sai do pedido inteiro a cada vez ([`fenkra_desenho::detalhar`]).
//!
//! A origem é um arquivo da pasta (`.fkp`, `.fka`, `.fkx`) ou a peça aberta, gravada numa pasta
//! temporária que some com a sessão: o desenho lê peça de arquivo.

use crate::pasta::Pasta;
use crate::{r6, ErroApi};
use fenkra_conversor::dwg::VersaoDwg;
use fenkra_core::Document;
use fenkra_desenho::detalhar::{conferir, detalhar, CotaEntre, Detalhado, Pedido, Vista};
use fenkra_desenho::lote::Modo;
use fenkra_desenho::modelo_folha::{self, ModeloFolha};
use fenkra_desenho::source::{Model, Models};
use fenkra_desenho::{export, DimKind, Format, Source, TableKind, TitleStyle};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Pasta temporária que se apaga sozinha.
pub(crate) struct Temporaria(pub PathBuf);

impl Temporaria {
    pub fn nova() -> Result<Temporaria, ErroApi> {
        static N: AtomicU64 = AtomicU64::new(0);
        let p = std::env::temp_dir().join(format!("fenkra-cli-{}-d{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&p).map_err(|e| ErroApi::novo("gravacao", format!("pasta temporária: {e}")))?;
        Ok(Temporaria(p))
    }
}

impl Drop for Temporaria {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// De onde a peça do desenho veio.
pub(crate) enum Origem {
    /// arquivo da pasta, pelo caminho relativo que a pessoa deu, e o caminho absoluto dele
    Arquivo(String, PathBuf),
    /// cópia da peça em edição
    Copia(#[allow(dead_code)] Temporaria, PathBuf),
}

impl Origem {
    fn caminho(&self) -> &Path {
        match self {
            Origem::Arquivo(_, p) | Origem::Copia(_, p) => p,
        }
    }

    pub fn da_peca(doc: &Document) -> Result<Origem, ErroApi> {
        let t = Temporaria::nova()?;
        let p = t.0.join("peca.fkp");
        std::fs::write(&p, doc.to_json()).map_err(|e| ErroApi::novo("gravacao", e.to_string()))?;
        Ok(Origem::Copia(t, p))
    }
}

/// O desenho em edição: a origem e o pedido.
pub(crate) struct Folha {
    pub origem: Origem,
    pub pedido: Pedido,
}

pub(crate) const EXTENSOES: [&str; 4] = ["pdf", "svg", "dxf", "dwg"];

fn formato(v: &Value) -> Result<Option<Format>, ErroApi> {
    let Some(t) = v.as_str() else {
        return if v.is_null() { Ok(None) } else { Err(ErroApi::argumento("`formato` é \"A4\", \"A3\", \"A2\", \"A1\" ou \"A0\"")) };
    };
    Ok(Some(match t.to_ascii_uppercase().as_str() {
        "AUTO" => return Ok(None),
        "A4" => Format::A4,
        "A3" => Format::A3,
        "A2" => Format::A2,
        "A1" => Format::A1,
        "A0" => Format::A0,
        o => return Err(ErroApi::argumento(format!("formato '{o}' não existe; use A4, A3, A2, A1, A0 ou auto"))),
    }))
}

/// `versao_dwg`: "2018" (padrão) ou "2000".
pub(crate) fn versao_dwg(v: &Value) -> Result<VersaoDwg, ErroApi> {
    let texto = match v {
        Value::Null => return Ok(VersaoDwg::default()),
        Value::String(s) => s.clone(),
        o => o.to_string(),
    };
    VersaoDwg::de_texto(&texto).ok_or_else(|| ErroApi::argumento("`versao_dwg` é \"2018\" ou \"2000\""))
}

/// `"1:5"`, `"2:1"`, `0.2` ou `"auto"`.
pub(crate) fn escala(v: &Value) -> Result<Option<f64>, ErroApi> {
    let ruim = || ErroApi::argumento("`escala` é \"1:5\", \"2:1\", um número (0.2) ou \"auto\"");
    let s = match v {
        Value::Null => return Ok(None),
        Value::Number(n) => n.as_f64().ok_or_else(ruim)?,
        Value::String(t) if t.eq_ignore_ascii_case("auto") => return Ok(None),
        Value::String(t) => match t.split_once(':') {
            Some((a, b)) => a.trim().parse::<f64>().map_err(|_| ruim())? / b.trim().parse::<f64>().map_err(|_| ruim())?,
            None => t.trim().replace(',', ".").parse().map_err(|_| ruim())?,
        },
        _ => return Err(ruim()),
    };
    if !(0.001..=100.).contains(&s) {
        return Err(ErroApi::argumento("a escala vai de 1:1000 a 100:1"));
    }
    Ok(Some(s))
}

pub(crate) fn vista(nome: &str, corte: Option<&str>) -> Result<Vista, ErroApi> {
    Ok(match nome {
        "frente" => Vista::Frente,
        "superior" | "topo" => Vista::Superior,
        "lateral" | "lado" | "esquerda" => Vista::Lateral,
        "isometrica" | "iso" => Vista::Isometrica,
        "planificada" => Vista::Planificada,
        "auxiliar" => Vista::Auxiliar,
        "corte" => Vista::Corte {
            horizontal: match corte {
                None | Some("vertical") => false,
                Some("horizontal") => true,
                Some(o) => return Err(ErroApi::argumento(format!("corte '{o}': use vertical ou horizontal"))),
            },
        },
        o => return Err(ErroApi::argumento(format!("vista '{o}' não existe; use frente, superior, lateral, isometrica, corte, planificada ou auxiliar"))),
    })
}

pub(crate) fn tabela(nome: &str) -> Result<TableKind, ErroApi> {
    Ok(match nome {
        "materiais" | "pecas" | "bom" => TableKind::Bom,
        "corte" => TableKind::CutList,
        "solda" => TableKind::Welds,
        "dobras" => TableKind::Bends,
        "furos" => TableKind::Holes,
        o => return Err(ErroApi::argumento(format!("tabela '{o}' não existe; use materiais, corte, solda, dobras ou furos"))),
    })
}

/// O que a origem pede por padrão: vistas, balões, solda e tabelas conforme a peça.
fn padrao_da_origem(origem: &Origem) -> Result<Pedido, ErroApi> {
    let mut m = Models::new(origem.caminho().parent().map(Path::to_path_buf));
    let fonte = fonte_de(origem.caminho());
    let l = m.load(&fonte);
    if let Some(e) = &l.error {
        return Err(ErroApi::novo("sem_solido", e.clone()));
    }
    let mut p = Pedido { vistas: vec![Vista::Frente, Vista::Superior, Vista::Lateral, Vista::Isometrica], cotas: true, norma: TitleStyle::Iso7200, ..Default::default() };
    match &l.model {
        Model::Part(doc) => {
            p.nome = doc.name.clone();
            if doc.sheet.is_some() {
                p.vistas.push(Vista::Planificada);
                p.tabelas.push(TableKind::Bends);
            }
            if !fenkra_solidos::cut_list(doc).is_empty() {
                p.tabelas.push(TableKind::CutList);
                p.baloes = true;
            }
            if doc.active_features().any(|(_, f)| matches!(f.kind, fenkra_core::FeatureKind::StructWeld(_) | fenkra_core::FeatureKind::StructLigacao(_))) {
                p.tabelas.push(TableKind::Welds);
                p.solda = true;
            }
        }
        Model::Asm(a) => {
            p.nome = a.name.clone();
            p.tabelas.push(TableKind::Bom);
            p.baloes = true;
        }
    }
    Ok(p)
}

/// Aplica os campos do pedido sobre o padrão.
pub(crate) fn ajustar(p: &mut Pedido, args: &Value) -> Result<(), ErroApi> {
    if !args["formato"].is_null() {
        p.formato = formato(&args["formato"])?;
    }
    if !args["escala"].is_null() {
        p.escala = escala(&args["escala"])?;
    }
    if let Some(n) = args["norma"].as_str() {
        p.norma = match n {
            "iso" => TitleStyle::Iso7200,
            "abnt" => TitleStyle::Abnt,
            "ansi" => TitleStyle::Ansi,
            o => return Err(ErroApi::argumento(format!("norma '{o}': use iso, abnt ou ansi"))),
        };
    }
    if let Some(n) = args["nome"].as_str() {
        p.nome = n.to_string();
    }
    let lista = |chave: &str| -> Result<Option<Vec<String>>, ErroApi> {
        match &args[chave] {
            Value::Null => Ok(None),
            Value::String(s) => Ok(Some(s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect())),
            Value::Array(l) => l.iter().map(|x| x.as_str().map(str::to_string).ok_or_else(|| ErroApi::argumento(format!("`{chave}` é uma lista de textos")))).collect::<Result<_, _>>().map(Some),
            _ => Err(ErroApi::argumento(format!("`{chave}` é uma lista de textos"))),
        }
    };
    if let Some(v) = lista("vistas")? {
        p.vistas = v.iter().map(|x| vista(x, args["corte"].as_str())).collect::<Result<_, _>>()?;
    } else if let Some(c) = args["corte"].as_str() {
        p.vistas.retain(|v| !matches!(v, Vista::Corte { .. }));
        p.vistas.push(vista("corte", Some(c))?);
    }
    if let Some(t) = lista("tabelas")? {
        p.tabelas = t.iter().map(|x| tabela(x)).collect::<Result<_, _>>()?;
    }
    if !args["entre"].is_null() {
        p.entre = entre(&args["entre"])?;
    }
    if !args["campos"].is_null() {
        let ruim = || ErroApi::argumento("`campos` é um objeto com o nome do campo do carimbo e o texto, ex.: {\"cliente\": \"Oficina\"}");
        p.campos = args["campos"].as_object().ok_or_else(ruim)?.iter().map(|(k, v)| Ok((k.clone(), v.as_str().ok_or_else(ruim)?.to_string()))).collect::<Result<_, ErroApi>>()?;
    }
    for (chave, campo) in [("cotas", &mut p.cotas), ("solda", &mut p.solda), ("baloes", &mut p.baloes), ("interromper", &mut p.interromper)] {
        if let Some(b) = args[chave].as_bool() {
            *campo = b;
        }
    }
    if let Some(m) = args["cotas_em"].as_str() {
        p.cotas_em = match m {
            "cadeia" => Some(Modo::Cadeia),
            "base" => Some(Modo::Base),
            "ordenada" => Some(Modo::Ordenada),
            "" | "gerais" => None,
            o => return Err(ErroApi::argumento(format!("cotas_em '{o}': use cadeia, base, ordenada ou gerais"))),
        };
    }
    Ok(())
}

/// `entre`: lista de `{de, para, tipo?, vista?}` com identificadores de pontos da peça.
pub(crate) fn entre(v: &Value) -> Result<Vec<CotaEntre>, ErroApi> {
    let uso = || ErroApi::argumento("`entre` é uma lista de {de, para, tipo (horizontal, vertical ou alinhada), vista}; use cotar com listar=true para ver os pontos");
    v.as_array()
        .ok_or_else(uso)?
        .iter()
        .map(|c| {
            if c.as_object().is_none_or(|o| o.keys().any(|k| !["de", "para", "tipo", "vista"].contains(&k.as_str()))) {
                return Err(uso());
            }
            let tipo = match c["tipo"].as_str().unwrap_or("horizontal") {
                "horizontal" => DimKind::Horizontal,
                "vertical" => DimKind::Vertical,
                "alinhada" => DimKind::Aligned,
                _ => return Err(uso()),
            };
            let ponto = |k: &str| c[k].as_str().map(str::to_string).ok_or_else(uso);
            let vista = c["vista"].as_str().map(|n| vista(n, None)).transpose()?;
            Ok(CotaEntre { de: ponto("de")?, para: ponto("para")?, tipo, vista })
        })
        .collect()
}

/// Carimbo ou folha de um DXF, DWG ou modelo de folha do programa.
pub(crate) fn carimbo(caminho: &Path) -> Result<ModeloFolha, ErroApi> {
    let erro = |e: String| ErroApi::novo("carimbo", e);
    if caminho.extension().is_some_and(|e| e.eq_ignore_ascii_case(modelo_folha::EXTENSAO)) {
        return ModeloFolha::ler(caminho).map_err(erro);
    }
    let mut bytes = std::fs::read(caminho).map_err(|e| erro(format!("{}: {e}", caminho.display())))?;
    if fenkra_conversor::dwg::e_dwg(&bytes) {
        bytes = fenkra_conversor::dwg::para_dxf(caminho).map_err(|e| erro(e.to_string()))?;
    }
    let nome = caminho.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    fenkra_desenho::carimbo::importar(&bytes, &nome, &Default::default()).map(|i| i.modelo).map_err(erro)
}

fn fonte_de(caminho: &Path) -> Source {
    Source { path: caminho.to_string_lossy().into_owned(), display_state: String::new(), hidden: vec![] }
}

impl Folha {
    /// Folha nova. Sem `completo`, começa só com o formato e a origem, para montar em passos.
    pub fn nova(origem: Origem, args: &Value, completo: bool) -> Result<Folha, ErroApi> {
        let mut pedido = padrao_da_origem(&origem)?;
        if !completo {
            pedido = Pedido { nome: pedido.nome, norma: pedido.norma, ..Default::default() };
        }
        ajustar(&mut pedido, args)?;
        Ok(Folha { origem, pedido })
    }

    /// Identificadores que a cota `entre` aceita, com a posição de cada um.
    pub fn pontos(&self) -> Result<Value, ErroApi> {
        let caminho = self.origem.caminho();
        let mut m = Models::new(caminho.parent().map(Path::to_path_buf));
        let ix = fenkra_desenho::pontos::indice(&mut m, &fonte_de(caminho)).map_err(|e| ErroApi::novo("desenho", e))?;
        Ok(json!({ "pontos": ix.listar().into_iter().map(|(id, q)| json!({ "id": id, "posicao": q.map(r6) })).collect::<Vec<_>>() }))
    }

    fn montar(&self) -> Result<(Detalhado, Models), ErroApi> {
        if self.pedido.vistas.is_empty() {
            return Err(ErroApi::novo("sem_vista", "a folha não tem vistas: use adicionar_vista (frente, superior, lateral, isometrica, corte ou planificada)"));
        }
        let caminho = self.origem.caminho();
        let mut m = Models::new(caminho.parent().map(Path::to_path_buf));
        let d = detalhar(&fonte_de(caminho), &mut m, &self.pedido).map_err(|e| ErroApi::novo("desenho", e))?;
        Ok((d, m))
    }

    fn resumo(det: &Detalhado, m: &mut Models) -> Value {
        let d = &det.desenho;
        let conf = conferir(d, m);
        let cotas: Vec<Value> = d
            .dims
            .iter()
            .filter_map(|c| {
                let v = d.view(c.view)?;
                let p = m.proj(d, c.view);
                let atual = fenkra_desenho::pontos::viva(c, &v.source, m).0;
                let c: &fenkra_desenho::Dim = &atual;
                let (val, _) = fenkra_desenho::layout::dim_value(c, v, &p)?;
                Some(json!({ "vista": v.name, "texto": fenkra_desenho::layout::dim_text(d, c, val), "valor": r6(val) }))
            })
            .collect();
        let tabelas: Vec<Value> = d
            .tables
            .iter()
            .map(|t| {
                let dados = m.table(t, d);
                json!({ "tabela": t.kind.label(), "colunas": dados.headers, "linhas": dados.rows })
            })
            .collect();
        json!({
            "formato": det.formato.label(),
            "escala": fenkra_desenho::scale_text(det.escala),
            "vistas": d.views.iter().map(|v| v.name.clone()).collect::<Vec<_>>(),
            "cotas": cotas,
            "baloes": d.notes.iter().filter(|n| n.kind == fenkra_desenho::NoteKind::Balloon).count(),
            "baloes_itens": d.notes.iter().filter(|n| n.kind == fenkra_desenho::NoteKind::Balloon).map(|n| n.text.clone()).collect::<Vec<_>>(),
            "simbolos_de_solda": d.notes.iter().filter(|n| n.kind == fenkra_desenho::NoteKind::Weld).count(),
            "tabelas": tabelas,
            "conferencia": { "textos": conf.textos, "sobrepostos": conf.sobrepostos, "fora_da_folha": conf.fora, "baloes_errados": conf.baloes_errados, "sem_balao": conf.sem_balao, "cotas_perdidas": conf.cotas_perdidas },
            "avisos": det.avisos,
            "pendencias": det.pendencias,
        })
    }

    pub fn estado(&self) -> Result<Value, ErroApi> {
        let (det, mut m) = self.montar()?;
        Ok(Self::resumo(&det, &mut m))
    }

    /// Grava a folha pela extensão: pdf, svg, dxf ou dwg.
    pub fn exportar(&self, pasta: &Pasta, arquivo: &str, sobrescrever: bool, versao: VersaoDwg) -> Result<Value, ErroApi> {
        let ext = Path::new(arquivo).extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
        if !EXTENSOES.contains(&ext.as_str()) {
            return Err(ErroApi::novo("formato", format!("desenho sai em pdf, svg, dxf ou dwg, não em '.{ext}'")));
        }
        let (det, mut m) = self.montar()?;
        let d = &det.desenho;
        let folha = d.sheets[0].id;
        pasta.gravar(arquivo, &EXTENSOES, sobrescrever, |p| {
            let caminho = p.to_str().ok_or_else(|| ErroApi::novo("gravacao", "caminho com caracteres inválidos"))?;
            if ext == "dwg" {
                let itens = fenkra_desenho::layout::sheet(d, folha, &mut m);
                fenkra_conversor::dwg::de_dxf_versao(&export::dxf(&itens), p, versao)?;
                return Ok(());
            }
            export::save(d, folha, &mut m, caminho).map_err(|e| ErroApi::novo("gravacao", e))
        })?;
        // o PDF leva todas as folhas; os outros formatos têm uma por arquivo
        let mut continuacao = vec![];
        for (i, sh) in d.sheets.iter().enumerate().skip(1).filter(|_| ext != "pdf") {
            let nome = format!("{}_folha{}.{ext}", &arquivo[..arquivo.len() - ext.len() - 1], i + 1);
            pasta.gravar(&nome, &EXTENSOES, sobrescrever, |p| {
                let caminho = p.to_str().ok_or_else(|| ErroApi::novo("gravacao", "caminho com caracteres inválidos"))?;
                if ext == "dwg" {
                    let itens = fenkra_desenho::layout::sheet(d, sh.id, &mut m);
                    fenkra_conversor::dwg::de_dxf_versao(&export::dxf(&itens), p, versao)?;
                    return Ok(());
                }
                export::save(d, sh.id, &mut m, caminho).map_err(|e| ErroApi::novo("gravacao", e))
            })?;
            continuacao.push(nome);
        }
        let mut r = Self::resumo(&det, &mut m);
        r["arquivo"] = json!(arquivo);
        r["folhas"] = json!(d.sheets.len());
        r["continuacao"] = json!(continuacao);
        Ok(r)
    }

    /// Grava o desenho editável (`.fkd`), que o aplicativo abre. Pede a origem num arquivo da pasta.
    pub fn salvar(&self, pasta: &Pasta, arquivo: &str, sobrescrever: bool) -> Result<Value, ErroApi> {
        let Origem::Arquivo(relativo, _) = &self.origem else {
            return Err(ErroApi::argumento("o desenho editável aponta para a peça num arquivo: grave a peça (.fkp) e refaça com `peca`"));
        };
        if relativo.to_ascii_lowercase().ends_with(".fkx") {
            return Err(ErroApi::argumento("o desenho editável aponta para uma peça .fkp ou uma montagem .fka"));
        }
        let (mut det, _) = self.montar()?;
        // caminho relativo à pasta do desenho
        let nivel = arquivo.replace('\\', "/").matches('/').count();
        let rel = format!("{}{}", "../".repeat(nivel), relativo.replace('\\', "/"));
        for v in &mut det.desenho.views {
            v.source.path.clone_from(&rel);
        }
        for t in &mut det.desenho.tables {
            t.source.path.clone_from(&rel);
        }
        let texto = det.desenho.to_json();
        pasta.gravar(arquivo, &["fkd"], sobrescrever, |p| std::fs::write(p, &texto).map_err(|e| ErroApi::novo("gravacao", e.to_string())))?;
        Ok(json!({ "arquivo": arquivo }))
    }
}
