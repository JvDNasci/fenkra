// SPDX-License-Identifier: LGPL-2.1-or-later
//! Kart, segunda rodada (B416): o que a oficina do avião ainda não faz. Gera a transmissão, põe as
//! juntas esféricas da direção e prova o movimento e as interferências.
//!
//! kart2 pecas PASTA ROTEIRO.json     coroa, pinhão e corrente, pelos geradores do programa
//! kart2 fechar PASTA ROTEIRO.json    esféricas, graus livres, provas de movimento e interferências

use fenkra_montagem::interferencia::{analisar, OpcoesInterf};
use fenkra_montagem::kin::{self, levar_a, Grau, JFrame, JRef, JointKind};
use fenkra_montagem::load::PartCache;
use fenkra_montagem::solve::solve;
use fenkra_core::Id;
use fenkra_montagem::{Assembly, Placement, V3};
use fenkra_solidos::transmissao_corrente::{corrente_documento, roda_documento, ParamLacoCorrente, ParamRoda};
use fenkra_solidos::{recompute, Status};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

type R<T> = Result<T, String>;

fn lista(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

fn txt(v: &Value) -> R<&str> {
    v.as_str().ok_or_else(|| format!("esperava texto, veio {v}"))
}

fn num(v: &Value) -> R<f64> {
    v.as_f64().ok_or_else(|| format!("esperava número, veio {v}"))
}

fn inteiro(v: &Value) -> R<u32> {
    v.as_u64().and_then(|n| u32::try_from(n).ok()).ok_or_else(|| format!("esperava inteiro, veio {v}"))
}

fn pecas(pasta: &Path, rot: &Value) -> R<usize> {
    let t = &rot["transmissao"];
    let corrente = txt(&t["corrente"])?;
    let mut docs = vec![];
    let mut dentes = vec![];
    for r in lista(&t["rodas"]) {
        let n = inteiro(&r["dentes"])?;
        dentes.push(n);
        docs.push((txt(&r["arquivo"])?, roda_documento(&ParamRoda::nova(corrente, n, num(&r["furo"])?))?));
    }
    let [dentes1, dentes2] = dentes[..] else { return Err("a corrente liga duas rodas".into()) };
    let laco = ParamLacoCorrente { corrente: corrente.into(), dentes1, dentes2, elos: inteiro(&t["elos"])?, centros: num(&t["centros"])?, com_rolos: true };
    docs.push((txt(&t["arquivo"])?, corrente_documento(&laco)?));
    let mut ruins = 0;
    for (arq, d) in docs {
        let r = recompute(&d);
        let erros: Vec<String> = r.status.iter().filter_map(|(id, s)| match s {
            Status::Error(e) | Status::Warning(e) => Some(format!("{}: {e}", d.name_of(*id))),
            _ => None,
        }).chain(r.param_error.clone()).collect();
        let volume: f64 = r.bodies.iter().map(|b| b.mass.volume).sum();
        let bom = erros.is_empty() && volume > 0.;
        ruins += usize::from(!bom);
        println!("{} {arq} volume {volume:.0} mm³ {}", if bom { "OK  " } else { "RUIM" }, erros.join("; "));
        std::fs::write(pasta.join(arq), d.to_json()).map_err(|e| format!("{arq}: {e}"))?;
    }
    Ok(ruins)
}

fn giros(a: &Assembly) -> HashMap<String, f64> {
    let pl: HashMap<Id, Placement> = a.nodes.iter().map(|n| (n.id, n.placement)).collect();
    a.joints.iter().filter_map(|j| kin::measure(j, &pl).map(|m| (j.name.clone(), m.0))).collect()
}

/// Escreve as interferências da posição e devolve quantas reprovam. As da corrente com as rodas saem à
/// parte: ela é um corpo parado, com rolos espaçados pelo arco, e só casa com os dentes por aproximação.
fn interferir(a: &Assembly, dir: &Path, cache: &mut PartCache, onde: &str) -> usize {
    let mut n = 0;
    for x in analisar(a, Some(dir), cache, &OpcoesInterf { tol: 1., ..Default::default() }) {
        let nomes = [x.a.nome.as_str(), x.b.nome.as_str()];
        let engrena = nomes.contains(&"Corrente") && (nomes.contains(&"Coroa") || nomes.contains(&"Pinhão"));
        n += usize::from(!engrena);
        println!("  {} {onde}: {} com {}, {:.1} mm³", if engrena { "corrente    " } else { "INTERFERÊNCIA" }, nomes[0], nomes[1], x.volume);
    }
    n
}

fn fechar(pasta: &Path, rot: &Value) -> R<usize> {
    let m = &rot["montagem"];
    let arq = pasta.join(txt(&m["arquivo"])?);
    let mut a = Assembly::from_json(&std::fs::read_to_string(&arq).map_err(|e| format!("{}: {e}", arq.display()))?)?;
    let mut ruins = 0;
    let mut diz = |bom: bool, t: String| {
        ruins += usize::from(!bom);
        println!("{} {t}", if bom { "OK  " } else { "RUIM" });
    };
    for e in lista(&m["esfericas"]) {
        let nome = txt(&e["nome"])?;
        // rodar de novo não duplica
        if a.joints.iter().any(|j| j.name == nome) {
            continue;
        }
        let lado = |a: &Assembly, v: &Value| -> R<JRef> {
            let c = txt(&v["c"])?;
            let comp = a.nodes.iter().find(|n| n.name == c).ok_or_else(|| format!("componente '{c}'"))?.id;
            let p: V3 = [num(&v["p"][0])?, num(&v["p"][1])?, num(&v["p"][2])?];
            Ok(JRef { comp, frame: JFrame::from_axis(p, [0., 0., 1.]) })
        };
        let (x, y) = (lado(&a, &e["a"])?, lado(&a, &e["b"])?);
        a.add_joint(JointKind::Spherical, x, y);
        if let Some(j) = a.joints.last_mut() {
            j.name = nome.into();
        }
    }
    let id_de = |a: &Assembly, nome: &str| a.joints.iter().find(|j| j.name == nome).map(|j| j.id).ok_or_else(|| format!("junta '{nome}'"));
    // fechar o laço pode mexer nas juntas livres: o projeto é com todas em zero
    for nome in ["Direção", "Motor", "Roda dianteira E", "Roda dianteira D"] {
        let id = id_de(&a, nome)?;
        levar_a(&mut a, id, Grau::Giro, 0.);
    }
    let s = solve(&mut a);
    diz(s.converged && s.failed.is_empty(), format!("resolve: resíduo {:.2e}, fora do lugar: {:?}", s.residual, s.failed.iter().map(|i| a.name_of(*i)).collect::<Vec<_>>()));
    let graus = m["graus"].as_u64().ok_or("falta 'graus' no roteiro")? as usize;
    diz(s.dof == graus, format!("graus livres: {} (esperado {graus})", s.dof));
    let fixos: Vec<&str> = a.nodes.iter().filter(|n| n.fixed && a.esqueleto != Some(n.id)).map(|n| n.name.as_str()).collect();
    diz(fixos == ["Quadro"], format!("peças fixas: {fixos:?}"));
    let base = a.clone();
    let mut cache = PartCache::default();
    let n = interferir(&base, pasta, &mut cache, "neutro");
    diz(n == 0, format!("neutro: {n} interferências"));
    for p in lista(&m["provas"]) {
        let (nome, valor) = (txt(&p["nome"])?, num(&p["valor"])?);
        let mut b = base.clone();
        let id = id_de(&b, txt(&p["junta"])?)?;
        let s = levar_a(&mut b, id, Grau::Giro, valor);
        let g = giros(&b);
        let mut bom = s.converged && (g.get(txt(&p["junta"])?).copied().unwrap_or(f64::NAN) - valor).abs() < 0.01;
        let mut medidas = vec![];
        for e in lista(&p["espera"]) {
            let (j, quer) = (txt(&e[0])?, num(&e[1])?);
            let tem = g.get(j).copied().unwrap_or(f64::NAN);
            bom &= (tem - quer).abs() < 0.01;
            medidas.push(format!("{j} {tem:.3}° (esperado {quer:.3}°)"));
        }
        let n = interferir(&b, pasta, &mut cache, nome);
        diz(bom && n == 0, format!("{nome}: {}; {n} interferências", medidas.join(", ")));
    }
    std::fs::write(&arq, base.to_json()).map_err(|e| format!("{}: {e}", arq.display()))?;
    Ok(ruins)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let feito = || -> R<usize> {
        let [cmd, pasta, rot] = &args[..] else { return Err("uso: kart2 pecas|fechar PASTA ROTEIRO.json".into()) };
        let t = std::fs::read_to_string(rot).map_err(|e| format!("{rot}: {e}"))?;
        let rot: Value = serde_json::from_str(&t).map_err(|e| e.to_string())?;
        match cmd.as_str() {
            "pecas" => pecas(Path::new(pasta), &rot),
            "fechar" => fechar(Path::new(pasta), &rot),
            c => Err(format!("etapa '{c}'")),
        }
    };
    match feito() {
        Ok(0) => println!("tudo certo"),
        Ok(n) => {
            println!("{n} conferências reprovadas");
            std::process::exit(1);
        }
        Err(e) => {
            println!("FALHA: {e}");
            std::process::exit(2);
        }
    }
}
