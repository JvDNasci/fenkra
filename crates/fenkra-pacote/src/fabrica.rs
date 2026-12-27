// SPDX-License-Identifier: LGPL-2.1-or-later
//! Pacote de fábrica (B612): tudo o que a oficina precisa para fazer as peças, num pedido só.
//!
//! ```text
//! destino.zip (ou pasta)
//! ├── manifesto.json                 arquivos com hash, peças e o que ficou faltando
//! ├── pdf/<nome>.pdf                 o desenho da peça; sem desenho no projeto, um feito na hora
//! ├── step/<nome>.step               o sólido de cada peça fabricada
//! ├── dxf/<nome>.dxf                 a planificada de cada peça de chapa, 1:1 em mm
//! ├── nc1/<nome>.nc1                 um arquivo DSTV por item de perfil
//! └── listas/lista_de_pecas.csv | lista_de_corte.csv
//! ```
//!
//! Os nomes saem de uma regra ([`REGRA`]): `{codigo}_rev{rev}_{esp}_{material}_q{qtd}`. O pedaço
//! entre `_` cujo dado está vazio some do nome, para não sobrar `rev_` de peça sem revisão.
//!
//! Antes de gerar, [`conferir`] recalcula as peças e diz o que falta ou impede um arquivo. Quem não
//! dá para fazer não derruba o resto: vira pendência no resultado e no manifesto.
//!
//! A origem das peças é o projeto ([`do_projeto`], com as revisões e as quantidades das montagens) ou
//! documentos soltos ([`de_documentos`]), como a peça em edição na linha de comando.

use crate::liberacao::{csv, escolher_pecas, seguro, step_de};
use fenkra_core::trabalho::Controle;
use fenkra_core::{Document, PartType};
use fenkra_desenho::detalhar::{detalhar, Pedido, Vista};
use fenkra_desenho::layout::{Align, Item, Prim};
use fenkra_desenho::source::Models;
use fenkra_desenho::{Drawing, Source, TableKind, TitleStyle};
use fenkra_montagem::bom::{bom, BomLevel};
use fenkra_montagem::Assembly;
use fenkra_project::arvore_produto::TipoNo;
use fenkra_project::Project;
use fenkra_solidos::Status;
use serde_json::json;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Regra de nome padrão.
pub const REGRA: &str = "{codigo}_rev{rev}_{esp}_{material}_q{qtd}";
/// Os campos que a regra aceita.
pub const CAMPOS_DA_REGRA: [&str; 6] = ["codigo", "nome", "rev", "esp", "material", "qtd"];

#[derive(Clone)]
pub struct PecaFabrica {
    pub doc: Document,
    /// código (PN); vazio = o nome vai no lugar, com aviso
    pub codigo: String,
    pub nome: String,
    pub revisao: String,
    pub quantidade: usize,
    /// arquivo de trabalho da peça, para achar o desenho dela
    pub arquivo: Option<PathBuf>,
}

impl PecaFabrica {
    pub fn solta(doc: Document, quantidade: usize) -> PecaFabrica {
        PecaFabrica { codigo: doc.props.pn.clone(), nome: doc.name.clone(), revisao: String::new(), quantidade, arquivo: None, doc }
    }
}

/// O que entra no pacote.
#[derive(Clone)]
pub struct Origem {
    pub titulo: String,
    pub pecas: Vec<PecaFabrica>,
    /// desenhos (`.fkd`) do projeto
    pub desenhos: Vec<PathBuf>,
    /// o que já se sabe que falta antes de olhar as peças
    pub pendencias: Vec<Pendencia>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpcoesFabrica {
    pub step: bool,
    pub pdf: bool,
    pub dxf: bool,
    pub nc1: bool,
    pub listas: bool,
    pub regra: String,
}

impl Default for OpcoesFabrica {
    fn default() -> Self {
        OpcoesFabrica { step: true, pdf: true, dxf: true, nc1: true, listas: true, regra: REGRA.into() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grau {
    /// um arquivo não sai
    Impede,
    /// o arquivo sai, mas falta um dado nele ou no nome
    Falta,
    /// só informa
    Nota,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pendencia {
    pub grau: Grau,
    pub peca: String,
    /// frase fixa em português (a interface traduz)
    pub motivo: &'static str,
    /// o que o programa viu (mensagem do cálculo, nome do item)
    pub detalhe: String,
}

impl Pendencia {
    fn nova(grau: Grau, peca: impl Into<String>, motivo: &'static str, detalhe: impl Into<String>) -> Pendencia {
        Pendencia { grau, peca: peca.into(), motivo, detalhe: detalhe.into() }
    }
    pub fn texto(&self) -> String {
        let mut s = String::new();
        if !self.peca.is_empty() {
            s += &format!("{}: ", self.peca);
        }
        s += self.motivo;
        if !self.detalhe.is_empty() {
            s += &format!(" ({})", self.detalhe);
        }
        s
    }
}

/// Falta dado ou algo impede? Então quem pediu precisa saber antes de gerar.
pub fn exige_confirmacao(l: &[Pendencia]) -> bool {
    l.iter().any(|p| p.grau != Grau::Nota)
}

pub const SEM_LIBERADA: &str = "nenhuma peça liberada no projeto";
/// Motivo de quem sai marcado [`INCOMPLETO`] se a pessoa confirmar.
pub const COM_ERRO: &str = "comando com erro: o arquivo sai marcado INCOMPLETO, sem esse comando";
pub const INCOMPLETO: &str = "INCOMPLETO";
pub const COMPRIMENTO_ERRADO: &str = "o comprimento do NC1 não bate com o sólido: o NC1 não sai";

fn canonico(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// As peças do projeto, na revisão liberada (`so_liberadas`) ou na versão atual, com a quantidade
/// somada das montagens de topo.
pub fn do_projeto(p: &Project, so_liberadas: bool) -> Result<Origem, String> {
    let escolhidas = escolher_pecas(p, so_liberadas, None);
    if escolhidas.is_empty() {
        return Err(if so_liberadas { SEM_LIBERADA.into() } else { "nenhuma peça no projeto".into() });
    }
    let mut pendencias = vec![];
    // uso: (arquivo, configuração) → quantidade em todas as montagens de topo
    let arv = p.arvore_produto();
    let mut usos: Vec<(PathBuf, String, usize)> = vec![];
    let mut montagens = 0;
    for &r in arv.raizes.iter().filter(|&&r| arv.nos[r].tipo == TipoNo::Montagem) {
        let f = &arv.nos[r].arquivo;
        match std::fs::read_to_string(f).map_err(|e| e.to_string()).and_then(|t| Assembly::from_json(&t)) {
            Ok(a) => {
                montagens += 1;
                for l in bom(&a, f.parent(), BomLevel::Pecas) {
                    let arq = canonico(&l.path);
                    match usos.iter_mut().find(|u| u.0 == arq && u.1 == l.config) {
                        Some(u) => u.2 += l.qty as usize,
                        None => usos.push((arq, l.config, l.qty as usize)),
                    }
                }
            }
            Err(e) => pendencias.push(Pendencia::nova(Grau::Falta, f.file_name().unwrap_or_default().to_string_lossy(), "montagem ilegível: as quantidades dela não entram", e)),
        }
    }
    if montagens == 0 {
        pendencias.push(Pendencia::nova(Grau::Falta, "", "o projeto não tem montagem: cada peça sai com quantidade 1", ""));
    }
    let mut pecas = vec![];
    let mut usados = HashSet::new();
    for (id, rev, hash) in escolhidas {
        let e = p.entry(id).map_err(|x| x.to_string())?;
        let arquivo = p.root.join(&e.file);
        let doc = match p.load_version(&hash) {
            Ok(d) => d,
            Err(x) => {
                pendencias.push(Pendencia::nova(Grau::Impede, &e.name, "a versão guardada não abre", x.to_string()));
                continue;
            }
        };
        let arq = canonico(&arquivo);
        let meus: Vec<(String, usize)> = usos.iter().filter(|u| u.0 == arq).map(|u| (u.1.clone(), u.2)).collect();
        usados.insert(arq.clone());
        if meus.is_empty() && montagens > 0 {
            pendencias.push(Pendencia::nova(Grau::Falta, &e.name, "peça fora das montagens: quantidade 1", ""));
        }
        let meus = if meus.is_empty() { vec![(String::new(), 1)] } else { meus };
        for (cfg, quantidade) in meus {
            let (doc, nome) = if cfg.is_empty() {
                (doc.clone(), e.name.clone())
            } else {
                match doc.com_configuracao(&cfg) {
                    Ok(d) => (d, format!("{} {cfg}", e.name)),
                    Err(x) => {
                        pendencias.push(Pendencia::nova(Grau::Impede, &e.name, "a configuração usada na montagem não existe na peça", x.to_string()));
                        continue;
                    }
                }
            };
            let codigo = if !cfg.is_empty() && !doc.props.pn.is_empty() { doc.props.pn.clone() } else { e.pn.clone() };
            pecas.push(PecaFabrica { doc, codigo, nome, revisao: rev.clone(), quantidade, arquivo: Some(arquivo.clone()) });
        }
    }
    // o que a montagem usa e não entra no pacote precisa aparecer antes de gerar
    for u in usos.iter().filter(|u| !usados.contains(&u.0)) {
        let nome = u.0.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        pendencias.push(Pendencia::nova(Grau::Falta, nome, "peça da montagem fica de fora: sem revisão liberada ou fora do projeto", format!("{} na montagem", u.2)));
    }
    let mut docs = vec![];
    for pasta in p.pastas_de_busca() {
        fenkra_project::relacoes::listar_documentos(&pasta, 6, &mut docs);
    }
    docs.retain(|f| f.extension().is_some_and(|x| x == "fkd"));
    docs.sort();
    docs.dedup();
    Ok(Origem { titulo: p.index.name.clone(), pecas, desenhos: docs, pendencias })
}

/// Peças soltas (a peça em edição, as de uma montagem), sem projeto.
pub fn de_documentos(titulo: &str, pecas: Vec<PecaFabrica>) -> Origem {
    Origem { titulo: titulo.into(), pecas, desenhos: vec![], pendencias: vec![] }
}

fn fabricada(p: &PecaFabrica) -> bool {
    !matches!(p.doc.props.part_type, PartType::Comprada | PartType::Hardware | PartType::Fantasma)
}

fn e_chapa(p: &PecaFabrica) -> bool {
    fenkra_solidos::planificada::e_chapa(&p.doc)
}

fn material_de(doc: &Document) -> String {
    match &doc.sheet {
        Some(s) if !s.material.trim().is_empty() && fenkra_solidos::planificada::e_chapa(doc) => s.material.trim().into(),
        _ => doc.props.material.trim().into(),
    }
}

fn espessura_de(doc: &Document) -> Option<f64> {
    if !fenkra_solidos::planificada::e_chapa(doc) {
        return None;
    }
    let vars = doc.eval_params().ok()?;
    fenkra_core::expr::eval_str(&doc.sheet.as_ref()?.thickness, &vars).ok()
}

/// Número sem zeros sobrando: 2 → "2", 1.5 → "1.5".
fn numero(v: f64) -> String {
    format!("{v:.2}").trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Sem acento: o arquivo vai para máquinas e sistemas que nem sempre leem UTF-8 no nome.
fn sem_acento(s: &str) -> String {
    const DE: &str = "áàâãäéèêëíìîïóòôõöúùûüçñÁÀÂÃÄÉÈÊËÍÌÎÏÓÒÔÕÖÚÙÛÜÇÑ";
    const PARA: &str = "aaaaaeeeeiiiiooooouuuucnAAAAAEEEEIIIIOOOOOUUUUCN";
    s.chars().map(|c| DE.chars().position(|x| x == c).and_then(|i| PARA.chars().nth(i)).unwrap_or(c)).collect()
}

/// Aplica a regra: o pedaço (separado por `_`) com um campo vazio some.
pub fn nome_por_regra(regra: &str, campos: &[(&str, &str)]) -> String {
    let regra = if regra.trim().is_empty() { REGRA } else { regra.trim() };
    let mut partes = vec![];
    for pedaco in regra.split('_') {
        let mut t = pedaco.to_string();
        let mut vazio = false;
        for (k, v) in campos {
            let marca = format!("{{{k}}}");
            if t.contains(&marca) {
                vazio |= v.trim().is_empty();
                t = t.replace(&marca, v.trim());
            }
        }
        if !vazio && !t.is_empty() {
            partes.push(t);
        }
    }
    seguro(&sem_acento(&partes.join("_")))
}

/// Campos desconhecidos na regra (`{espessura}` em vez de `{esp}`).
pub fn regra_invalida(regra: &str) -> Option<String> {
    let mut resto = regra;
    while let Some(i) = resto.find('{') {
        let Some(f) = resto[i..].find('}') else { return Some(resto[i..].into()) };
        let campo = &resto[i + 1..i + f];
        if !CAMPOS_DA_REGRA.contains(&campo) {
            return Some(format!("{{{campo}}}"));
        }
        resto = &resto[i + f + 1..];
    }
    None
}

struct Nomes<'a> {
    regra: &'a str,
    usados: HashSet<String>,
}

impl Nomes<'_> {
    fn peca(&self, p: &PecaFabrica, codigo: &str, esp: &str, material: &str, qtd: usize) -> String {
        let codigo = if codigo.trim().is_empty() { p.nome.as_str() } else { codigo };
        nome_por_regra(self.regra, &[("codigo", codigo), ("nome", &p.nome), ("rev", &p.revisao), ("esp", esp), ("material", material), ("qtd", &qtd.to_string())])
    }
    /// Caminho dentro do pacote; nome repetido ganha `_2`, `_3`…
    fn caminho(&mut self, pasta: &str, base: &str, ext: &str) -> String {
        let mut n = format!("{pasta}/{base}.{ext}");
        let mut k = 2;
        while !self.usados.insert(n.to_ascii_lowercase()) {
            n = format!("{pasta}/{base}_{k}.{ext}");
            k += 1;
        }
        n
    }
}

/// O que dá para saber de uma peça sem gravar nada.
struct Exame {
    pendencias: Vec<Pendencia>,
    tem_solido: bool,
    plana: Option<fenkra_solidos::planificada::Planificada>,
    perfis: Vec<fenkra_solidos::st_dstv::PecaNc>,
}

fn examinar(p: &PecaFabrica, o: &OpcoesFabrica) -> Exame {
    let nome = if p.codigo.is_empty() { p.nome.clone() } else { format!("{} {}", p.codigo, p.nome) };
    let mut l = vec![];
    let mut falta = |grau, motivo, detalhe: String| l.push(Pendencia::nova(grau, &nome, motivo, detalhe));
    if p.codigo.trim().is_empty() {
        falta(Grau::Falta, "sem código (PN): o nome da peça vai no arquivo", String::new());
    }
    if !fabricada(p) {
        return Exame { pendencias: l, tem_solido: false, plana: None, perfis: vec![] };
    }
    if material_de(&p.doc).is_empty() {
        falta(Grau::Falta, "sem material", String::new());
    }
    if p.revisao.trim().is_empty() {
        falta(Grau::Falta, "sem revisão: o nome sai sem ela", String::new());
    }
    // um cache só para a peça: a forma, a planificada e a conferência saem do mesmo cálculo
    let mut cache = fenkra_solidos::Cache::default();
    let r = fenkra_solidos::recompute_cached(&p.doc, &mut cache);
    if let Some(e) = &r.param_error {
        falta(Grau::Impede, "parâmetro inválido", e.clone());
    }
    for f in &p.doc.features {
        match r.status.get(&f.id) {
            Some(Status::Error(m)) => falta(Grau::Falta, COM_ERRO, format!("{}: {m}", f.name)),
            // membro em que só parte das linhas gerou sólido
            Some(Status::Warning(m)) if m.contains(fenkra_solidos::MEMBRO_FALHOU) => falta(Grau::Falta, COM_ERRO, format!("{}: {m}", f.name)),
            _ => {}
        }
    }
    let tem_solido = cache.forma_final(&p.doc).is_some_and(|s| s.mass().volume > 1e-9);
    if !tem_solido {
        falta(Grau::Impede, "a peça não tem sólido: nenhum arquivo de fabricação sai dela", String::new());
        return Exame { pendencias: l, tem_solido, plana: None, perfis: vec![] };
    }
    let mut plana = None;
    if e_chapa(p) {
        match fenkra_solidos::planificada::planificar_com(&p.doc, &mut cache) {
            Ok(x) if x.valida() => plana = Some(x),
            Ok(x) => falta(Grau::Impede, "a planificada não serve para cortar: sem DXF", x.problemas().join("; ")),
            Err(e) => falta(Grau::Impede, "a chapa não planifica: sem DXF", e),
        }
    }
    let perfis = fenkra_solidos::st_dstv::pecas_nc(&p.doc);
    if o.nc1 {
        for x in &perfis {
            if let Some(m) = &x.impede {
                falta(Grau::Impede, COMPRIMENTO_ERRADO, format!("item {}: {m}", x.item));
            }
            for f in &x.faltas {
                falta(Grau::Falta, "o NC1 não descreve um detalhe do perfil", format!("item {}: {f}", x.item));
            }
        }
    }
    Exame { pendencias: l, tem_solido, plana, perfis }
}

/// O que falta, antes de gerar. `None` = cancelado.
pub fn conferir(origem: &Origem, o: &OpcoesFabrica, ctl: &Controle) -> Option<Vec<Pendencia>> {
    let _memoria = fenkra_solidos::lembrar_estrutura();
    ctl.definir_total(origem.pecas.len() as u32);
    let mut l = origem.pendencias.clone();
    if let Some(c) = regra_invalida(&o.regra) {
        l.push(Pendencia::nova(Grau::Falta, "", "a regra de nome tem um campo que não existe", c));
    }
    for p in &origem.pecas {
        if ctl.cancelado() {
            return None;
        }
        l.extend(examinar(p, o).pendencias);
        ctl.avancar();
    }
    Some(l)
}

/// Pasta temporária que se apaga sozinha: o desenho lê a peça de um arquivo.
struct Temporaria(PathBuf);

impl Temporaria {
    fn nova() -> Result<Temporaria, String> {
        static N: AtomicU64 = AtomicU64::new(0);
        let p = std::env::temp_dir().join(format!("fenkra_fabrica_{}_{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&p).map_err(|e| e.to_string())?;
        Ok(Temporaria(p))
    }
    /// Grava a peça na revisão do pacote.
    fn peca(&self, i: usize, p: &PecaFabrica) -> Result<Source, String> {
        let f = self.0.join(format!("peca{i}.fkp"));
        std::fs::write(&f, p.doc.to_json()).map_err(|e| e.to_string())?;
        Ok(Source { path: f.to_string_lossy().into_owned(), display_state: String::new(), hidden: vec![] })
    }
}

impl Drop for Temporaria {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Aviso em vermelho no alto e atravessado na folha: a peça tem comando com erro.
fn carimbar_incompleto(tam: [f64; 2], itens: &mut Vec<Item>, motivo: &str) {
    let curto: String = motivo.chars().take(100).collect();
    for (pos, text, size, angle) in [
        ([tam[0] / 2., tam[1] - 7.], format!("{INCOMPLETO}: {curto}. Não fabricar sem conferir."), 4., 0.),
        ([tam[0] / 2., tam[1] / 2.], INCOMPLETO.to_string(), 22., 30.),
    ] {
        itens.push(Item { owner: None, prim: Prim::Text { pos, text, size, angle, align: Align::Center }, color: Some([200, 0, 0]), width: None, bold: true, alert: false, camada: None });
    }
}

fn pdf_do_desenho(d: &Drawing, m: &mut Models, incompleto: Option<&str>) -> Result<Vec<u8>, String> {
    let paginas: Vec<_> = d
        .sheets
        .iter()
        .map(|s| {
            let mut itens = fenkra_desenho::layout::sheet_impressa(d, s.id, m);
            if let Some(motivo) = incompleto {
                carimbar_incompleto(s.size(), &mut itens, motivo);
            }
            (s.size(), itens)
        })
        .collect();
    if paginas.is_empty() {
        return Err("desenho sem folhas".into());
    }
    Ok(fenkra_desenho::export::pdf(&paginas))
}

/// Desenho feito na hora para a peça sem desenho no projeto: três vistas e isométrica cotadas, a
/// planificada e a tabela de dobras na chapa, a lista de corte no quadro.
fn desenho_automatico(p: &PecaFabrica, fonte: &Source, incompleto: Option<&str>) -> Result<Vec<u8>, String> {
    let mut pedido = Pedido {
        nome: if p.codigo.is_empty() { p.nome.clone() } else { format!("{} {}", p.codigo, p.nome) },
        vistas: vec![Vista::Frente, Vista::Superior, Vista::Lateral, Vista::Isometrica],
        cotas: true,
        norma: TitleStyle::Iso7200,
        ..Default::default()
    };
    if e_chapa(p) {
        pedido.vistas.push(Vista::Planificada);
        pedido.tabelas.push(TableKind::Bends);
    }
    if !fenkra_solidos::cut_list(&p.doc).is_empty() {
        pedido.tabelas.push(TableKind::CutList);
        pedido.baloes = true;
    }
    let mut m = Models::new(None);
    let det = detalhar(fonte, &mut m, &pedido)?;
    pdf_do_desenho(&det.desenho, &mut m, incompleto)
}

#[derive(Clone, Debug)]
pub struct Pacote {
    /// (nome dentro do pacote, bytes); o manifesto é o primeiro
    pub arquivos: Vec<(String, Vec<u8>)>,
    pub pendencias: Vec<Pendencia>,
}

/// Gera o pacote. Peça ou arquivo que não sai vira pendência; só o pacote vazio é erro.
pub fn gerar(origem: &Origem, o: &OpcoesFabrica, ctl: &Controle) -> Result<Pacote, String> {
    let _memoria = fenkra_solidos::lembrar_estrutura();
    if let Some(c) = regra_invalida(&o.regra) {
        return Err(format!("a regra de nome tem um campo que não existe: {c} (use {{codigo}}, {{nome}}, {{rev}}, {{esp}}, {{material}}, {{qtd}})"));
    }
    // duas passadas pelas peças: conferir e gravar
    ctl.definir_total((2 * origem.pecas.len() + origem.desenhos.len()) as u32);
    let temp = Temporaria::nova()?;
    let mut nomes = Nomes { regra: &o.regra, usados: HashSet::new() };
    let mut arquivos: Vec<(String, Vec<u8>)> = vec![];
    let mut pendencias = origem.pendencias.clone();
    let mut lista = vec![];
    // peças que já têm PDF saído de um desenho do projeto
    let mut com_pdf = vec![false; origem.pecas.len()];
    let fontes: Vec<Option<Source>> = origem.pecas.iter().enumerate().map(|(i, p)| temp.peca(i, p).ok()).collect();
    // os exames vêm antes dos nomes: peça com comando em erro leva INCOMPLETO no nome
    let mut exames = vec![];
    for p in &origem.pecas {
        if ctl.cancelado() {
            return Err(crate::CANCELADO.into());
        }
        exames.push(examinar(p, o));
        ctl.avancar();
    }
    let incompletos: Vec<Option<String>> = exames
        .iter()
        .map(|e| {
            let m: Vec<&str> = e.pendencias.iter().filter(|x| x.motivo == COM_ERRO).map(|x| x.detalhe.as_str()).collect();
            (!m.is_empty()).then(|| m.join("; "))
        })
        .collect();
    let marcar = |nome: String, sim: bool| if sim && !nome.ends_with(INCOMPLETO) { format!("{nome}_{INCOMPLETO}") } else { nome };
    let bases: Vec<String> = origem
        .pecas
        .iter()
        .zip(&incompletos)
        .map(|(p, i)| marcar(nomes.peca(p, &p.codigo, &espessura_de(&p.doc).map(|e| format!("{}mm", numero(e))).unwrap_or_default(), &material_de(&p.doc), p.quantidade), i.is_some()))
        .collect();

    // desenhos do projeto: o da peça leva o nome da peça e é desenhado sobre a revisão do pacote
    for f in &origem.desenhos {
        if ctl.cancelado() {
            return Err(crate::CANCELADO.into());
        }
        ctl.avancar();
        if !o.pdf {
            continue;
        }
        let stem = seguro(&sem_acento(&f.file_stem().unwrap_or_default().to_string_lossy()));
        let d = match std::fs::read_to_string(f).map_err(|e| e.to_string()).and_then(|t| Drawing::from_json(&t)) {
            Ok(d) => d,
            Err(e) => {
                pendencias.push(Pendencia::nova(Grau::Falta, stem, "desenho ilegível", e));
                continue;
            }
        };
        let dir = f.parent().unwrap_or(Path::new("."));
        let alvo = |s: &Source| canonico(&if Path::new(&s.path).is_relative() { dir.join(&s.path) } else { PathBuf::from(&s.path) });
        let meus: Vec<usize> = origem
            .pecas
            .iter()
            .enumerate()
            .filter(|(_, p)| p.arquivo.as_ref().is_some_and(|a| d.views.iter().any(|v| alvo(&v.source) == canonico(a))))
            .map(|(i, _)| i)
            .collect();
        let so_montagem = d.views.iter().all(|v| v.source.path.to_ascii_lowercase().ends_with(".fka"));
        if meus.is_empty() && !so_montagem {
            pendencias.push(Pendencia::nova(Grau::Nota, stem, "desenho de peça que não está no pacote: não entra", ""));
            continue;
        }
        // as vistas e tabelas passam a ler a revisão que vai para a fábrica
        let mut copia = d.clone();
        let trocar = |s: &mut Source| {
            let a = alvo(s);
            let i = meus.iter().copied().find(|&i| origem.pecas[i].arquivo.as_ref().is_some_and(|p| canonico(p) == a));
            match i.and_then(|i| fontes[i].as_ref()) {
                Some(n) => s.path.clone_from(&n.path),
                None => s.path = a.to_string_lossy().into_owned(),
            }
        };
        copia.views.iter_mut().for_each(|v| trocar(&mut v.source));
        copia.tables.iter_mut().for_each(|t| trocar(&mut t.source));
        let mut m = Models::new(Some(dir.to_path_buf()));
        let aviso: Vec<&str> = meus.iter().filter_map(|&i| incompletos[i].as_deref()).collect();
        let aviso = (!aviso.is_empty()).then(|| aviso.join("; "));
        match pdf_do_desenho(&copia, &mut m, aviso.as_deref()) {
            Ok(b) => {
                let base = marcar(meus.first().map_or(stem.clone(), |&i| bases[i].clone()), aviso.is_some());
                arquivos.push((nomes.caminho("pdf", &base, "pdf"), b));
                meus.iter().for_each(|&i| com_pdf[i] = true);
            }
            Err(e) => pendencias.push(Pendencia::nova(Grau::Impede, stem, "o PDF do desenho não saiu", e)),
        }
    }

    let mut corte = vec![];
    for (i, (p, ex)) in origem.pecas.iter().zip(exames).enumerate() {
        if ctl.cancelado() {
            return Err(crate::CANCELADO.into());
        }
        pendencias.extend(ex.pendencias);
        let base = &bases[i];
        let material = material_de(&p.doc);
        let esp = espessura_de(&p.doc);
        let codigo = if p.codigo.is_empty() { &p.nome } else { &p.codigo };
        let incompleto = incompletos[i].as_deref();
        let mut meus: Vec<String> = arquivos.iter().filter(|(n, _)| com_pdf[i] && n.starts_with(&format!("pdf/{base}."))).map(|(n, _)| n.clone()).collect();
        if ex.tem_solido {
            if o.step {
                match step_de(&p.doc) {
                    Ok(b) => {
                        let n = nomes.caminho("step", base, "step");
                        meus.push(n.clone());
                        arquivos.push((n, b));
                    }
                    Err(e) => pendencias.push(Pendencia::nova(Grau::Impede, codigo, "o STEP não saiu", e)),
                }
            }
            if o.pdf && !com_pdf[i] {
                match fontes[i].as_ref().ok_or_else(|| "pasta temporária".to_string()).and_then(|f| desenho_automatico(p, f, incompleto)) {
                    Ok(b) => {
                        let n = nomes.caminho("pdf", base, "pdf");
                        meus.push(n.clone());
                        arquivos.push((n, b));
                        pendencias.push(Pendencia::nova(Grau::Nota, codigo, "sem desenho no projeto: o PDF foi desenhado automaticamente", ""));
                    }
                    Err(e) => pendencias.push(Pendencia::nova(Grau::Impede, codigo, "o PDF não saiu", e)),
                }
            }
            if let Some(plana) = &ex.plana {
                if o.dxf {
                    let n = nomes.caminho("dxf", base, "dxf");
                    meus.push(n.clone());
                    arquivos.push((n, fenkra_solidos::planificada::dxf(plana).into_bytes()));
                }
                corte.push(vec![
                    codigo.clone(),
                    "chapa".into(),
                    String::new(),
                    esp.map(numero).unwrap_or_default(),
                    numero(plana.propriedades.largura),
                    numero(plana.propriedades.altura),
                    String::new(),
                    material.clone(),
                    p.quantidade.to_string(),
                ]);
            }
            for x in &ex.perfis {
                let mut x = x.clone();
                x.quantidade *= p.quantidade;
                let designacao = x.designacao.clone();
                if o.nc1 && x.impede.is_none() {
                    let nome = marcar(nomes.peca(p, &format!("{codigo}-i{:02}", x.item), &designacao, &x.material, x.quantidade), incompleto.is_some());
                    let n = nomes.caminho("nc1", &nome, "nc1");
                    meus.push(n.clone());
                    arquivos.push((n, fenkra_solidos::st_dstv::nc1(&x, &origem.titulo, codigo).into_bytes()));
                }
                corte.push(vec![
                    codigo.clone(),
                    "perfil".into(),
                    format!("{} {designacao}", x.item),
                    String::new(),
                    if x.impede.is_some() { "CONFERIR".into() } else { numero(x.comprimento) },
                    String::new(),
                    format!("{}/{}", numero(x.cortes[0].abs().max(x.cortes[2].abs())), numero(x.cortes[1].abs().max(x.cortes[3].abs()))),
                    x.material.clone(),
                    x.quantidade.to_string(),
                ]);
            }
        }
        lista.push((
            vec![
                codigo.clone(),
                p.nome.clone(),
                p.revisao.clone(),
                material,
                esp.map(numero).unwrap_or_default(),
                p.quantidade.to_string(),
                if !fabricada(p) { "comprada" } else if ex.plana.is_some() || e_chapa(p) { "chapa" } else if !ex.perfis.is_empty() { "perfis" } else { "usinada ou outra" }.to_string(),
            ],
            meus,
        ));
        ctl.avancar();
    }
    if arquivos.is_empty() && !o.listas {
        return Err("nada para gravar no pacote".into());
    }
    if o.listas {
        let tabela = |cabecalho: &str, linhas: Vec<Vec<String>>| {
            let mut s = format!("{cabecalho}\n");
            for l in linhas {
                s += &l.iter().map(|x| csv(x)).collect::<Vec<_>>().join(";");
                s.push('\n');
            }
            s.into_bytes()
        };
        let pecas = lista.iter().map(|(l, a)| l.iter().cloned().chain([a.join(" ")]).collect()).collect();
        arquivos.push(("listas/lista_de_pecas.csv".into(), tabela("Código;Nome;Revisão;Material;Espessura (mm);Quantidade;Tipo;Arquivos", pecas)));
        arquivos.push(("listas/lista_de_corte.csv".into(), tabela("Código;Tipo;Item;Espessura (mm);Comprimento ou largura (mm);Altura (mm);Cortes (graus);Material;Quantidade", corte)));
    }
    let manifesto = json!({
        "formato": "fenkra-fabrica", "versao": 1,
        "projeto": origem.titulo,
        "data": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
        "regra": o.regra,
        "arquivos": arquivos.iter().map(|(n, b)| json!({"nome": n, "bytes": b.len(), "blake3": blake3::hash(b).to_hex().to_string()})).collect::<Vec<_>>(),
        "pendencias": pendencias.iter().map(Pendencia::texto).collect::<Vec<_>>(),
        "incompletos": pendencias.iter().filter(|x| x.motivo == COM_ERRO).map(|x| json!({"peca": x.peca, "motivo": x.detalhe})).collect::<Vec<_>>(),
    });
    arquivos.insert(0, ("manifesto.json".into(), serde_json::to_vec_pretty(&manifesto).map_err(|e| e.to_string())?));
    Ok(Pacote { arquivos, pendencias })
}

/// Destino terminado em `.zip` vira um ZIP; senão, uma pasta com os mesmos nomes.
pub fn gravar(p: &Pacote, destino: &Path) -> Result<(), String> {
    let erro = |f: &Path, e: std::io::Error| format!("{}: {e}", f.display());
    if destino.extension().is_some_and(|x| x.eq_ignore_ascii_case("zip")) {
        let zip = fenkra_project::pacote::escrever_zip(&p.arquivos)?;
        if let Some(d) = destino.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(d).map_err(|e| erro(d, e))?;
        }
        return std::fs::write(destino, zip).map_err(|e| erro(destino, e));
    }
    for (n, b) in &p.arquivos {
        let f = destino.join(n);
        if let Some(d) = f.parent() {
            std::fs::create_dir_all(d).map_err(|e| erro(d, e))?;
        }
        std::fs::write(&f, b).map_err(|e| erro(&f, e))?;
    }
    Ok(())
}
