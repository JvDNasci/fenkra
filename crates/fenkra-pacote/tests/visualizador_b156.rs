// SPDX-License-Identifier: LGPL-2.1-or-later
//! B156: as instruções de montagem no pacote do visualizador, prontas para o cliente percorrer, e nada
//! da máquina de quem exporta no arquivo.

use fenkra_core::*;
use fenkra_montagem::display::{Cam, Explosao, ModoPasso, PassoExplosao};
use fenkra_montagem::instrucoes::PassoInstrucao;
use fenkra_montagem::{Assembly, NodeKind, Placement};
use fenkra_pacote::cliente::{self, Capa};
use fenkra_pacote::{de_montagem, pagina_html, Opcoes, Pacote};
use serde_json::Value;
use std::path::{Path, PathBuf};

fn pasta(nome: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("fenkra_b156_{nome}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn bloco(dir: &Path, arquivo: &str, pn: &str, tam: [f64; 2], alto: &str) {
    let mut d = Document::new(arquivo);
    d.props.pn = pn.into();
    let mut data = SketchData::default();
    {
        let mut al = || d.alloc();
        data.add_rect(&mut al, [0., 0.], tam, false);
    }
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind(alto.into()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
    std::fs::write(dir.join(format!("{arquivo}.fkp")), d.to_json()).unwrap();
}

/// Base 100 × 60 × 10, quatro pinos de 6 × 6 × 30 e uma tampa em cima.
fn caixa(dir: &Path) -> (Assembly, Id) {
    bloco(dir, "base", "B-1", [100., 60.], "10");
    bloco(dir, "pino", "P-1", [6., 6.], "30");
    bloco(dir, "tampa", "T-1", [100., 60.], "8");
    let mut a = Assembly::new("Caixa");
    let peca = |p: &str| NodeKind::Part { path: format!("{p}.fkp") };
    let em = |x, y, z| Placement { origin: [x, y, z], ..Default::default() };
    let base = a.add_component("Base", peca("base"), em(0., 0., 0.), None);
    let pinos: Vec<Id> = [(4., 4.), (90., 4.), (4., 50.), (90., 50.)].iter().map(|(x, y)| a.add_component("Pino", peca("pino"), em(*x, *y, 10.), None)).collect();
    let tampa = a.add_component("Tampa", peca("tampa"), em(0., 0., 40.), None);
    let sobe = |nome: &str, comps: Vec<Id>, dist| PassoExplosao { nome: nome.into(), comps, modo: ModoPasso::Linear { dir: [0., 0., 1.], dist }, suprimido: false };
    let mut e = Explosao::nova("Abrir");
    e.passos = vec![sobe("Feche a tampa", vec![tampa], 60.), sobe("Coloque os pinos", pinos.clone(), 40.)];
    a.explosoes = vec![e];
    a.instrucoes.passos = ["Apoie a base", "Coloque os pinos", "Feche a tampa"].iter().map(|n| PassoInstrucao { nome: n.to_string(), ..Default::default() }).collect();
    a.por_no_passo(0, &[base]);
    a.por_no_passo(1, &pinos);
    a.por_no_passo(2, &[tampa]);
    a.instrucoes.passos[1].explosao = Some("Abrir".into());
    a.instrucoes.passos[2].explosao = Some("Abrir".into());
    (a, tampa)
}

/// Ids dos componentes com este nome, na ordem da árvore. A montagem não repete nome: o segundo pino é
/// "Pino.2".
fn ids(p: &Pacote, nome: &str) -> Vec<String> {
    p.manifesto["arvore"].as_array().unwrap().iter().filter(|e| e["pai"].is_null() && e["nome"].as_str().is_some_and(|n| n == nome || n.strip_prefix(nome).is_some_and(|r| r.starts_with('.')))).map(|e| e["id"].as_str().unwrap().to_string()).collect()
}

fn lista(v: &Value) -> Vec<String> {
    let mut l: Vec<String> = v.as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
    l.sort();
    l
}

fn perto(v: &Value, esperado: f64) {
    let x = v.as_f64().unwrap();
    assert!((x - esperado).abs() < 1e-3, "{x} e não {esperado}");
}

#[test]
fn passos_da_instrucao_com_pecas_novas_ocultas_e_afastadas() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dir = pasta("passos");
    let (mut a, _) = caixa(&dir);
    a.instrucoes.titulo = "Monte a caixa".into();
    a.instrucoes.passos[1].texto = "Um pino em cada canto.".into();
    a.instrucoes.passos[2].camera = Some(Cam { target: [50., 30., 40.], yaw: -1.2, pitch: 0.4, dist: 500., ortho: false });
    let p = de_montagem(&a, &dir, &Opcoes::default()).unwrap();
    // gravado e lido de volta, para valer o que chega ao navegador
    let p = Pacote::ler(&p.bytes().unwrap()).unwrap();
    p.validar().unwrap();
    let (base, mut pinos, tampa) = (ids(&p, "Base"), ids(&p, "Pino"), ids(&p, "Tampa"));
    pinos.sort();
    assert_eq!((base.len(), pinos.len(), tampa.len()), (1, 4, 1));
    let i = &p.manifesto["instrucoes"];
    assert_eq!(i["titulo"], "Monte a caixa");
    let s = i["passos"].as_array().unwrap();
    assert_eq!(s.len(), 3);

    // passo 1: só a base, sem explosão; pinos e tampa ainda não apareceram
    assert_eq!(lista(&s[0]["novas"]), base);
    assert!(lista(&s[0]["antes"]).is_empty() && s[0]["deslocamentos"].as_array().unwrap().is_empty());
    let mut resto = [pinos.clone(), tampa.clone()].concat();
    resto.sort();
    assert_eq!(lista(&s[0]["ocultas"]), resto);
    assert!(s[0]["camera"].is_null());

    // passo 2: os quatro pinos sobem 40; centro montado em z = 10 + 30/2 = 25, o balão fica em 65
    assert_eq!(s[1]["texto"], "Um pino em cada canto.");
    assert_eq!((lista(&s[1]["novas"]), lista(&s[1]["antes"]), lista(&s[1]["ocultas"])), (pinos.clone(), base.clone(), tampa.clone()));
    let d = s[1]["deslocamentos"].as_array().unwrap();
    assert_eq!(d.len(), 4);
    for x in d {
        perto(&x["d"][0], 0.);
        perto(&x["d"][1], 0.);
        perto(&x["d"][2], 40.);
    }
    assert_eq!(s[1]["lista"].as_array().unwrap().len(), 1);
    assert_eq!(s[1]["lista"][0]["quantidade"], 4);
    assert_eq!(s[1]["baloes"].as_array().unwrap().len(), 1, "um balão por item, não por peça");
    perto(&s[1]["baloes"][0]["ponto"][2], 65.);

    // passo 3: a tampa sobe 60; centro em z = 40 + 8/2 = 44, o balão fica em 104; nada mais oculto
    assert_eq!(lista(&s[2]["novas"]), tampa);
    assert_eq!(lista(&s[2]["antes"]).len(), 5);
    assert!(lista(&s[2]["ocultas"]).is_empty());
    perto(&s[2]["deslocamentos"][0]["d"][2], 60.);
    perto(&s[2]["baloes"][0]["ponto"][2], 104.);
    assert!(s[2]["camera"].is_object());

    // a página do cliente leva as mesmas instruções e continua válida
    let c = cliente::preparar(&p, &Capa::default(), false).unwrap();
    c.validar().unwrap();
    assert_eq!(c.manifesto["instrucoes"]["passos"].as_array().unwrap().len(), 3);
    assert_eq!(c.manifesto["instrucoes"]["passos"][1]["texto"], "Um pino em cada canto.");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn montagem_sem_instrucoes_nao_ganha_a_chave() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dir = pasta("sem");
    let (mut a, _) = caixa(&dir);
    a.instrucoes.passos.clear();
    let p = de_montagem(&a, &dir, &Opcoes::default()).unwrap();
    assert!(p.manifesto.get("instrucoes").is_none());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn caminho_da_maquina_nao_vai_no_pacote() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dir = pasta("privado");
    let (mut a, _) = caixa(&dir);
    // uma peça por caminho absoluto, em outra pasta, e outra que não existe
    let fora = pasta("pasta-pessoal");
    std::fs::copy(dir.join("pino.fkp"), fora.join("pino.fkp")).unwrap();
    let caminho = |n: &str| fora.join(n).display().to_string();
    a.add_component("De fora", NodeKind::Part { path: caminho("pino.fkp") }, Placement::default(), None);
    a.add_component("Sumida", NodeKind::Part { path: caminho("sumida.fkp") }, Placement::default(), None);
    let p = de_montagem(&a, &dir, &Opcoes::default()).unwrap();
    assert!(!p.avisos().is_empty(), "a peça que falta continua avisada");
    let mut tudo = p.manifesto.to_string();
    for (nome, b) in &p.arquivos {
        tudo.push_str(nome);
        tudo.push_str(&String::from_utf8_lossy(b));
    }
    assert!(tudo.contains("fora-"), "o arquivo de fora vira um código");
    assert!(!tudo.contains("pasta-pessoal"), "a pasta vazou");
    let h = pagina_html(Some(&p.bytes().unwrap()));
    assert!(!h.contains("pasta-pessoal"));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::remove_dir_all(&fora).ok();
}
