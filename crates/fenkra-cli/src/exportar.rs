// SPDX-License-Identifier: LGPL-2.1-or-later
//! `exportar` pela extensão, com os escritores que o programa já tem: STEP e IGES pelo kernel,
//! as malhas abertas, BREP e 3DM pelo conversor, IFC da estrutura e NC1 pelos do estrutural, e o DXF da chapa
//! planificada. Tudo é gerado numa pasta temporária, com o nome final, e só então copiado para a
//! pasta do projeto: alguns escritores gravam um arquivo ao lado (o `.mtl` do OBJ) ou põem o nome
//! dentro do arquivo.

use std::cell::RefCell;
use crate::desenho::Temporaria;
use crate::pasta::Pasta;
use crate::ErroApi;
use fenkra_conversor::dwg::VersaoDwg;
use fenkra_conversor::{Formato, ModeloNeutro, OpcoesExportar, Registro};
use fenkra_core::Document;
use fenkra_kernel::Shape;
use serde_json::{json, Value};
use std::path::Path;

#[rustfmt::skip]
pub(crate) const EXTENSOES: [&str; 26] = ["step", "stp", "iges", "igs", "stl", "3mf", "obj", "ifc", "nc1", "dxf", "dwg", "mtl", "brep", "3dm", "ply", "amf", "gltf", "glb", "wrl", "vrml", "x3d", "dae", "usda", "usdz", "off", "3ds"];

/// O que cada formato lê, grava e carrega, da mesma matriz que a tela usa.
pub(crate) fn formatos() -> Value {
    let linhas: Vec<Value> = Registro::default()
        .matriz()
        .into_iter()
        .map(|l| {
            let c = &l.capacidades;
            json!({ "formato": l.formato.nome(), "extensoes": l.formato.extensoes(), "le": c.ler, "grava": c.gravar, "leva": c.leva(), "provedor": l.provedor })
        })
        .collect();
    let externos: Vec<Value> = fenkra_conversor::externo::conversores()
        .into_iter()
        .map(|c| {
            let f = c.ficha.as_ref();
            json!({ "ficha": c.arquivo, "nome": f.map(|f| &f.nome), "le": f.map(|f| &f.le), "saida": f.map(|f| &f.saida), "origem": f.map(|f| &f.origem), "limitacao": f.map(|f| &f.limitacao), "situacao": c.estado.frase() })
        })
        .collect();
    json!({ "formatos": linhas, "conversores_externos": externos, "exportar": EXTENSOES.iter().filter(|e| **e != "mtl").collect::<Vec<_>>() })
}

/// O que há para exportar: a peça (documento e forma) ou a montagem (uma forma composta).
pub(crate) enum Conteudo<'a> {
    /// documento, forma no estado atual e o cache do cálculo dele
    Peca(&'a Document, Shape, &'a RefCell<&'a mut fenkra_solidos::Cache>),
    Montagem(String, Shape),
}

fn modelo(c: &Conteudo) -> Result<ModeloNeutro, ErroApi> {
    Ok(match c {
        Conteudo::Peca(doc, ..) => ModeloNeutro::de_documento(doc)?,
        Conteudo::Montagem(nome, forma) => ModeloNeutro::de_forma(Formato::Step, nome, forma.clone()),
    })
}

fn gravar_em(temp: &Path, arquivo: &str, c: &Conteudo, ext: &str, versao: VersaoDwg) -> Result<Vec<String>, ErroApi> {
    let base = Path::new(arquivo);
    let nome = base.file_name().and_then(|n| n.to_str()).ok_or_else(|| ErroApi::novo("caminho_fora", format!("'{arquivo}' não é um nome de arquivo")))?;
    let destino = temp.join(nome);
    let texto = destino.to_str().ok_or_else(|| ErroApi::novo("gravacao", "caminho com caracteres inválidos"))?;
    let escreve = |conteudo: String| std::fs::write(&destino, conteudo).map_err(|e| ErroApi::novo("gravacao", e.to_string()));
    match (ext, c) {
        ("step" | "stp", Conteudo::Peca(_, f, _) | Conteudo::Montagem(_, f)) => f.export_step(texto)?,
        ("dxf" | "dwg", Conteudo::Peca(doc, _, cache)) => {
            if doc.sheet.is_none() {
                return Err(ErroApi::novo("formato", "o DXF (ou DWG) direto é o da chapa planificada, e esta peça não é de chapa (use definir_chapa e criar parede). Para o desenho 2D de qualquer peça, use detalhar com saida .dxf"));
            }
            let p = fenkra_solidos::planificada::planificar_com(doc, &mut cache.borrow_mut()).map_err(|e| ErroApi::novo("chapa", e))?;
            if !p.valida() {
                return Err(ErroApi::novo("chapa", format!("a planificada não serve para cortar: {}", p.problemas().join("; "))));
            }
            let texto_dxf = fenkra_solidos::planificada::dxf(&p);
            if ext == "dwg" {
                fenkra_conversor::dwg::de_dxf_versao(&texto_dxf, &destino, versao)?;
            } else {
                escreve(texto_dxf)?;
            }
        }
        ("dxf" | "dwg", Conteudo::Montagem(..)) => return Err(ErroApi::novo("formato", "o DXF direto é de chapa planificada: para o desenho da montagem use detalhar com saida .dxf")),
        ("nc1", Conteudo::Peca(doc, ..)) => {
            let pecas = fenkra_solidos::st_dstv::pecas_nc(doc);
            if pecas.is_empty() {
                return Err(ErroApi::novo("formato", "NC1 é a linguagem de máquina de perfil de aço: esta peça não tem membro estrutural (crie com adicionar tipo=membro)"));
            }
            if let Some(p) = pecas.iter().find(|p| p.impede.is_some()) {
                return Err(ErroApi::novo("comprimento", format!("item {}: o comprimento não bate com o sólido ({})", p.item, p.impede.as_deref().unwrap_or_default())));
            }
            let tronco = base.file_stem().and_then(|n| n.to_str()).unwrap_or("item");
            let pasta_rel = base.parent().filter(|p| !p.as_os_str().is_empty()).map(|p| format!("{}/", p.to_string_lossy().replace('\\', "/"))).unwrap_or_default();
            let mut feitos = vec![];
            for p in &pecas {
                let n = if pecas.len() == 1 { nome.to_string() } else { format!("{tronco}-item{:02}.nc1", p.item) };
                std::fs::write(temp.join(&n), fenkra_solidos::st_dstv::nc1(p, &doc.name, &doc.name)).map_err(|e| ErroApi::novo("gravacao", e.to_string()))?;
                feitos.push(format!("{pasta_rel}{n}"));
            }
            return Ok(feitos);
        }
        ("nc1", Conteudo::Montagem(..)) => return Err(ErroApi::novo("formato", "NC1 sai de uma peça com membros estruturais, não da montagem")),
        ("ifc", Conteudo::Peca(doc, ..)) if !fenkra_solidos::structural_members(doc).is_empty() => {
            let ifc = fenkra_solidos::st_ifc::ifc_da_estrutura(doc).map_err(|e| ErroApi::novo("gravacao", e))?;
            escreve(ifc.texto)?;
        }
        (e, _) if e != "svg" && e != "mtl" && EXTENSOES.contains(&e) => {
            Registro::default().gravar(&modelo(c)?, &destino, &OpcoesExportar::default())?;
        }
        ("pdf" | "svg", _) => return Err(ErroApi::novo("formato", format!("'.{ext}' é desenho 2D: use detalhar com saida .{ext} (ou exportar_desenho)"))),
        _ => return Err(ErroApi::novo("formato", format!("extensão '.{ext}' não é exportada; use step, iges, brep, 3dm, stl, 3mf, obj, ply, amf, off, 3ds, gltf, glb, wrl, x3d, dae, usda, usdz, ifc, nc1, dxf ou dwg (chapa). O comando `formatos` mostra o que cada um leva"))),
    }
    let mut feitos = vec![arquivo.replace('\\', "/")];
    if ext == "obj" && destino.with_extension("mtl").is_file() {
        feitos.push(Path::new(arquivo).with_extension("mtl").to_string_lossy().replace('\\', "/"));
    }
    Ok(feitos)
}

pub(crate) fn exportar(pasta: &Pasta, c: &Conteudo, arquivo: &str, sobrescrever: bool, versao: VersaoDwg) -> Result<Value, ErroApi> {
    let ext = Path::new(arquivo).extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    if ext == "mtl" {
        return Err(ErroApi::novo("formato", "o .mtl sai junto do .obj: peça o .obj"));
    }
    let temp = Temporaria::nova()?;
    let feitos = gravar_em(&temp.0, arquivo, c, &ext, versao)?;
    // confere todos antes de gravar o primeiro: nada fica pela metade
    if !sobrescrever {
        for f in &feitos {
            if pasta.para_ler(f, &EXTENSOES).is_ok() {
                return Err(ErroApi::novo("ja_existe", format!("'{f}' já existe; peça `sobrescrever` para trocar")));
            }
        }
    }
    for f in &feitos {
        let de = temp.0.join(Path::new(f).file_name().unwrap_or_default());
        pasta.gravar(f, &EXTENSOES, sobrescrever, |p| std::fs::copy(&de, p).map(|_| ()).map_err(|e| ErroApi::novo("gravacao", e.to_string())))?;
    }
    let mut r = json!({ "arquivo": feitos[0] });
    if feitos.len() > 1 {
        r["arquivos"] = json!(feitos);
    }
    Ok(r)
}
