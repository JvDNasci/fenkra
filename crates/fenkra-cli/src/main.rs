// SPDX-License-Identifier: LGPL-2.1-or-later
//! `fenkra-cli`: comandos do Fenkra sem interface. Toda resposta é um JSON na saída padrão.

mod ia_terminal;

use fenkra_cli::pasta::Pasta;
use fenkra_cli::{envelope, filho, saida, ErroApi, Isolamento, Sessao, API_VERSAO};
use serde_json::{json, Value};
use std::io::{BufRead, Write};

const AJUDA: &str = "\
uso: fenkra-cli [--pasta DIR] COMANDO [argumentos]

  versao | comandos
  formatos                      o que cada formato de arquivo lê, grava e leva
  recalcular PECA               status de cada item, volume e caixa
  medir PECA                    volume, área, centroide, inércia e caixa
  parametros PECA
  definir PECA NOME EXPR --saida ARQ [--sobrescrever]
  exportar PECA SAIDA.EXT [--sobrescrever]
                                pela extensão: step, iges, brep, 3dm, stl, 3mf, obj, ply, amf,
                                off, 3ds, gltf, glb, wrl, x3d, dae, usda, usdz, ifc, nc1, dxf (chapa)
  conjunto_saida DESENHO.fkd [NOME] [--sobrescrever]
  familia PECA.fkp PASTA [step|stl] [--sobrescrever]
  pacote_fabrica [PECA] --saida X.zip|PASTA [--gerar-com-faltas] [--todas] [--regra R] [--sobrescrever]
                                pacote de fábrica do projeto da --pasta, ou da PECA: PDF, STEP, DXF
                                das chapas, NC1 dos perfis e listas
  detalhar PECA --saida X.pdf [--saida X.dxf] [--formato A3] [--escala 1:5] [--vistas LISTA]
           [--tabelas LISTA] [--corte vertical|horizontal] [--norma iso|abnt|ansi] [--versao-dwg 2000]
                                desenho 2D cotado em pdf, svg, dxf ou dwg; PECA pode ser .fka
  custos PECA|X.fka [--modelo precos.json] [--quantidade N] [--saida X.csv]
                                custo, margem e preço; sem --modelo, preços de exemplo
  lista_de_corte PECA | lista_de_solda PECA | verificar_soldas PECA
  biblioteca [BUSCA]            fixadores e perfis: M8, \"tubo 40x3\"
  topologia ARQ | faces ARQ | cilindros ARQ | planos ARQ | caixa ARQ
  features ARQ                  features inferidas (furos, filetes, chanfros)
  comparar ALVO ARQ             checador de similaridade
  reproduzir REGISTRO.jsonl --saida ARQ.fkx [--sobrescrever]
  roteiro ARQ.json [NOME=VALOR ...] [--simular] [--saida PECA.fkx] [--sobrescrever]
                                comandos em JSON com parâmetros, repetição e condição; --simular só
                                mostra o que sairia
  ia estado | ia ligar ENDERECO MODELO [VARIAVEL_DA_CHAVE] | ia desligar
  ia pedir \"TEXTO\" [PECA] --saida proposta.json
                                experimental, desligado por padrão: pede um roteiro a um modelo de
                                linguagem nesta máquina, mostra tudo antes de enviar e grava a
                                proposta para você revisar; nada é aplicado sozinho
  ver PECA [--vista V] [--corte EIXO=POS[:maior]] [--zoom Z] [--tamanho LxA] --saida X.png
                                imagem da peça sem abrir o aplicativo; V: frente, tras, topo, base,
                                esquerda, direita, iso ou todas (quatro vistas); corte z=10 tira o
                                que passa de z = 10 mm, z=10:maior tira o que fica abaixo
  visualizar ARQ --saida X.fkv [--html X.html] [--decimar F] [--compactar]
                                pacote de visualização para o navegador (.fkp, .fka ou .fkd);
                                --compactar grava as malhas com a extensão glTF meshopt
  servir                        um pedido JSON por linha na entrada padrão

`fenkra-cli ajuda COMANDO` (ou COMANDO --help) explica cada um com exemplo; exemplos prontos em
exemplos/cli/.

PECA é .fkx ou .fkp; ARQ pode ser também .step. Todo caminho fica dentro de --pasta (padrão: a pasta
atual). Nada é sobrescrito sem --sobrescrever. Saída: 0 ok, 1 erro do comando, 2 uso errado.
";

struct Linha {
    pasta: String,
    sobrescrever: bool,
    saida: Option<String>,
    html: Option<String>,
    decimar: Option<f64>,
    compactar: bool,
    vista: Option<String>,
    corte: Option<String>,
    zoom: Option<f64>,
    tamanho: Option<String>,
    resto: Vec<String>,
    /// todas as `--saida`, para o `detalhar`
    saidas: Vec<String>,
    ajuda: bool,
    simular: bool,
    gerar_com_faltas: bool,
    todas: bool,
    regra: Option<String>,
    /// opções do desenho, já no formato dos argumentos da API
    desenho: serde_json::Map<String, Value>,
}

fn ler_argumentos() -> Result<Linha, String> {
    let mut l = Linha {
        pasta: ".".into(),
        sobrescrever: false,
        saida: None,
        html: None,
        decimar: None,
        compactar: false,
        vista: None,
        corte: None,
        zoom: None,
        tamanho: None,
        resto: vec![],
        saidas: vec![],
        ajuda: false,
        simular: false,
        gerar_com_faltas: false,
        todas: false,
        regra: None,
        desenho: serde_json::Map::new(),
    };
    let mut a = std::env::args().skip(1);
    while let Some(x) = a.next() {
        match x.as_str() {
            "--pasta" => l.pasta = a.next().ok_or("--pasta pede um caminho")?,
            "--saida" => {
                let v = a.next().ok_or("--saida pede um caminho")?;
                l.saidas.push(v.clone());
                l.saida = Some(v);
            }
            "--help" | "-h" => l.ajuda = true,
            "--gerar-com-faltas" => l.gerar_com_faltas = true,
            "--todas" => l.todas = true,
            "--simular" => l.simular = true,
            "--regra" => l.regra = Some(a.next().ok_or("--regra pede o modelo do nome")?),
            "--formato" | "--escala" | "--vistas" | "--tabelas" | "--norma" | "--nome" | "--versao-dwg" | "--modelo" | "--quantidade" => {
                let v = a.next().ok_or_else(|| format!("{x} pede um valor"))?;
                l.desenho.insert(x[2..].replace('-', "_"), json!(v));
            }
            "--html" => l.html = Some(a.next().ok_or("--html pede um caminho")?),
            "--decimar" => {
                let v = a.next().ok_or("--decimar pede uma fração")?;
                l.decimar = Some(v.replace(',', ".").parse().map_err(|_| "--decimar pede um número de 0,01 a 1")?);
            }
            "--compactar" => l.compactar = true,
            "--vista" => l.vista = Some(a.next().ok_or("--vista pede o nome da vista")?),
            "--corte" => l.corte = Some(a.next().ok_or("--corte pede EIXO=POSICAO (no detalhar: vertical ou horizontal)")?),
            "--tamanho" => l.tamanho = Some(a.next().ok_or("--tamanho pede LARGURAxALTURA")?),
            "--zoom" => {
                let v = a.next().ok_or("--zoom pede um número")?;
                l.zoom = Some(v.replace(',', ".").parse().map_err(|_| "--zoom pede um número de 0,1 a 50")?);
            }
            "--sobrescrever" => l.sobrescrever = true,
            _ if x.starts_with("--") => return Err(format!("opção desconhecida: {x} (veja `fenkra-cli ajuda`)")),
            _ => l.resto.push(x),
        }
    }
    Ok(l)
}

/// `z=10` ou `x=-5:maior` vira o objeto de corte da API.
fn corte_da_linha(c: &str) -> Result<Value, String> {
    let (eixo, resto) = c.split_once('=').ok_or("o corte é EIXO=POSICAO, por exemplo z=10")?;
    let (pos, lado) = resto.split_once(':').unwrap_or((resto, "menor"));
    let posicao: f64 = pos.replace(',', ".").parse().map_err(|_| "a posição do corte é um número em mm")?;
    Ok(json!({ "eixo": eixo.trim(), "posicao": posicao, "lado": lado.trim() }))
}

/// Uma linha de comando vira uma sequência de comandos da sessão; a resposta é a do último.
fn plano(l: &Linha) -> Result<Vec<(&'static str, Value)>, String> {
    let r: Vec<&str> = l.resto.iter().map(String::as_str).collect();
    let abrir = |p: &str| ("abrir", json!({ "arquivo": p }));
    let saida = || l.saida.clone().ok_or("falta --saida");
    let topologia = |a: &str, s: &[&str]| vec![("topologia", json!({ "arquivo": a, "secoes": s }))];
    Ok(match r.as_slice() {
        ["versao"] => vec![("versao", json!({}))],
        ["comandos"] => vec![("comandos", json!({}))],
        ["formatos"] => vec![("formatos", json!({}))],
        ["recalcular", p] => vec![abrir(p), ("recalcular", json!({}))],
        ["medir", p] => vec![abrir(p), ("medir", json!({}))],
        ["ver", p] => {
            let mut a = json!({ "saida": saida()?, "sobrescrever": l.sobrescrever });
            if let Some(v) = &l.vista {
                a["vista"] = json!(v);
            }
            if let Some(z) = l.zoom {
                a["zoom"] = json!(z);
            }
            if let Some(t) = &l.tamanho {
                let (w, h) = t.split_once(['x', 'X']).ok_or("--tamanho é LARGURAxALTURA, por exemplo 800x600")?;
                a["largura"] = json!(w.trim().parse::<u32>().map_err(|_| "largura inválida em --tamanho")?);
                a["altura"] = json!(h.trim().parse::<u32>().map_err(|_| "altura inválida em --tamanho")?);
            }
            if let Some(c) = &l.corte {
                a["corte"] = corte_da_linha(c)?;
            }
            vec![abrir(p), ("ver", a)]
        }
        ["parametros", p] => vec![abrir(p), ("parametros", json!({}))],
        ["definir", p, nome, expr] => vec![
            abrir(p),
            (
                "definir_parametro",
                json!({ "nome": nome, "expressao": expr }),
            ),
            (
                "salvar",
                json!({ "arquivo": saida()?, "sobrescrever": l.sobrescrever }),
            ),
        ],
        ["exportar", p, s] => vec![
            abrir(p),
            (
                "exportar",
                json!({ "arquivo": s, "sobrescrever": l.sobrescrever, "versao_dwg": l.desenho.get("versao_dwg") }),
            ),
        ],
        ["pacote_fabrica", resto @ ..] if resto.len() <= 1 => {
            let mut a = json!({ "saida": saida()?, "sobrescrever": l.sobrescrever, "gerar_com_faltas": l.gerar_com_faltas });
            if let Some(r) = &l.regra {
                a["regra"] = json!(r);
            }
            match resto.first() {
                Some(p) => vec![abrir(p), ("pacote_fabrica", a)],
                None => {
                    a["so_liberadas"] = json!(!l.todas);
                    vec![("pacote_fabrica", a)]
                }
            }
        }
        ["custos", p] => {
            let mut a = json!({ "sobrescrever": l.sobrescrever });
            for k in ["modelo", "quantidade"] {
                if let Some(v) = l.desenho.get(k) {
                    a[k] = v.clone();
                }
            }
            if let Some(s) = &l.saida {
                a["saida"] = json!(s);
            }
            if p.to_ascii_lowercase().ends_with(".fka") {
                a["montagem"] = json!(p);
                vec![("custos", a)]
            } else {
                vec![abrir(p), ("custos", a)]
            }
        }
        ["detalhar", p] => {
            let mut a = Value::Object(l.desenho.clone());
            a["peca"] = json!(p);
            a["sobrescrever"] = json!(l.sobrescrever);
            a["saida"] = json!(l.saidas);
            if let Some(c) = &l.corte {
                a["corte"] = json!(c);
            }
            if l.saidas.is_empty() {
                return Err("falta --saida (por exemplo --saida desenho.pdf)".into());
            }
            vec![("detalhar", a)]
        }
        ["lista_de_corte", p] => vec![abrir(p), ("lista_de_corte", json!({}))],
        ["lista_de_solda", p] => vec![abrir(p), ("lista_de_solda", json!({}))],
        ["verificar_soldas", p] => vec![abrir(p), ("verificar_soldas", json!({}))],
        ["biblioteca"] => vec![("biblioteca", json!({}))],
        ["biblioteca", busca] => vec![("biblioteca", json!({ "busca": busca }))],
        ["topologia", a] => vec![("topologia", json!({ "arquivo": a }))],
        ["faces", a] => topologia(a, &["faces"]),
        ["cilindros", a] => topologia(a, &["cilindros"]),
        ["planos", a] => topologia(a, &["planos"]),
        ["caixa", a] => topologia(a, &["caixa"]),
        ["features", a] => vec![("features", json!({ "arquivo": a }))],
        ["comparar", alvo, a] => vec![("comparar", json!({ "alvo": alvo, "arquivo": a }))],
        ["roteiro", a, valores @ ..] => {
            let mut v = serde_json::Map::new();
            for x in valores {
                let (n, e) = x.split_once('=').ok_or_else(|| format!("'{x}': os valores do roteiro são NOME=VALOR"))?;
                v.insert(n.trim().to_string(), json!(e.trim()));
            }
            let mut passos = vec![("roteiro", json!({ "arquivo": a, "valores": v, "simular": l.simular }))];
            if let (Some(s), false) = (&l.saida, l.simular) {
                passos.push(("salvar", json!({ "arquivo": s, "sobrescrever": l.sobrescrever })));
            }
            passos
        }
        ["reproduzir", a] => vec![
            ("reproduzir", json!({ "arquivo": a })),
            (
                "salvar",
                json!({ "arquivo": saida()?, "sobrescrever": l.sobrescrever }),
            ),
        ],
        [c, ..] => {
            return Err(match fenkra_cli::ajuda::texto(c) {
                Some(t) => format!("argumentos errados para '{c}'.\n\n{t}"),
                None => format!("comando '{c}' não existe; {}", fenkra_cli::ajuda::parecidos(c)),
            })
        }
        [] => return Err("falta o comando".into()),
    })
}

fn escrever(alvo: &mut impl Write, v: &Value) -> std::io::Result<()> {
    writeln!(alvo, "{v}")?;
    alvo.flush()
}

/// Modo de serviço, usado pela API Python: `{"id": ..., "comando": ..., "args": {...}}` por linha.
fn servir(mut sessao: Sessao, alvo: &mut impl Write) -> std::io::Result<()> {
    for linha in std::io::stdin().lock().lines() {
        let linha = linha?;
        // o PowerShell abre o tubo com marca de ordem de bytes, e a primeira linha se perderia
        let linha = linha.trim_start_matches('\u{feff}');
        if linha.trim().is_empty() {
            continue;
        }
        let (id, resposta) = match serde_json::from_str::<Value>(linha) {
            Ok(p) => {
                let comando = p["comando"].as_str().unwrap_or_default().to_string();
                (p["id"].clone(), sessao.executar(&comando, &p["args"]))
            }
            Err(e) => (
                Value::Null,
                Err(ErroApi::argumento(format!("pedido não é JSON: {e}"))),
            ),
        };
        let mut v = envelope(resposta);
        v["id"] = id;
        escrever(alvo, &v)?;
    }
    Ok(())
}

/// `conjunto_saida <desenho.fkd> [nome]`: gera os conjuntos salvos no desenho (todos, ou o nomeado).
fn conjunto_de_saida(pasta: &std::path::Path, args: &[String], sobrescrever: bool) -> i32 {
    let Some(arquivo) = args.first() else {
        eprintln!("uso: conjunto_saida <desenho.fkd> [nome do conjunto]");
        return 2;
    };
    let caminho = pasta.join(arquivo);
    let d = match std::fs::read_to_string(&caminho).map_err(|e| e.to_string()).and_then(|s| fenkra_desenho::Drawing::from_json(&s)) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("não abriu o desenho {arquivo}: {e}");
            return 1;
        }
    };
    let conjuntos: Vec<_> = d.saidas.iter().filter(|c| args.get(1).is_none_or(|n| &c.nome == n)).collect();
    if conjuntos.is_empty() {
        eprintln!("o desenho não tem conjunto de saída com esse nome; crie em Conjuntos de saída e salve");
        return 1;
    }
    let mut m = fenkra_desenho::source::Models::new(caminho.parent().map(std::path::Path::to_path_buf));
    let mut codigo = 0;
    for c in conjuntos {
        match fenkra_conversor::saidas::gerar(&d, &mut m, &caminho, c, sobrescrever) {
            Ok(g) => {
                g.arquivos.iter().for_each(|a| println!("{a}"));
                g.falhas.iter().for_each(|f| eprintln!("{f}"));
                codigo |= i32::from(!g.falhas.is_empty());
            }
            Err(e) => {
                eprintln!("{e}");
                codigo = 1;
            }
        }
    }
    codigo
}

/// `familia <peça.fkp> <pasta> [formato]`: um arquivo por configuração.
fn familia_em_lote(pasta: &std::path::Path, args: &[String], sobrescrever: bool) -> i32 {
    let (Some(peca), Some(saida)) = (args.first(), args.get(1)) else {
        eprintln!("uso: familia <peça.fkp> <pasta de saída> [step|stl]");
        return 2;
    };
    match fenkra_cli::familia::gerar(&pasta.join(peca), &pasta.join(saida), args.get(2).map_or("step", String::as_str), sobrescrever) {
        Ok((feitos, falhas)) => {
            feitos.iter().for_each(|a| println!("{a}"));
            falhas.iter().for_each(|f| eprintln!("{f}"));
            i32::from(!falhas.is_empty())
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some(filho::ARGUMENTO) {
        std::process::exit(filho::principal());
    }
    let l = match ler_argumentos() {
        Ok(l) => l,
        Err(m) => {
            eprintln!("{m}\n\n{AJUDA}");
            std::process::exit(2);
        }
    };
    let pedido = match l.resto.first().map(String::as_str) {
        Some("ajuda") => Some(l.resto.get(1).cloned()),
        c if l.ajuda => Some(c.map(str::to_string)),
        None => {
            print!("{AJUDA}");
            std::process::exit(2);
        }
        _ => None,
    };
    if let Some(c) = pedido {
        match c.as_deref().map(|c| (c, fenkra_cli::ajuda::texto(c))) {
            Some((_, Some(t))) => print!("{t}"),
            // estes são da linha de comando, não da sessão
            Some((c, None)) if c != "visualizar" && c != "servir" && c != "ia" && c != "conjunto_saida" && c != "familia" => {
                eprintln!("comando '{c}' não existe; {}", fenkra_cli::ajuda::parecidos(c));
                std::process::exit(2);
            }
            _ => print!("{AJUDA}"),
        }
        std::process::exit(0);
    }
    if l.resto.first().is_some_and(|c| c == "conjunto_saida") {
        std::process::exit(conjunto_de_saida(std::path::Path::new(&l.pasta), &l.resto[1..], l.sobrescrever));
    }
    if l.resto.first().is_some_and(|c| c == "familia") {
        std::process::exit(familia_em_lote(std::path::Path::new(&l.pasta), &l.resto[1..], l.sobrescrever));
    }
    let mut alvo = match saida::reservar_stdout() {
        Ok(f) => f,
        Err(e) => {
            eprintln!("saída padrão indisponível: {e}");
            std::process::exit(1);
        }
    };
    let isolamento = std::env::current_exe().map_or(Isolamento::Local, Isolamento::Processo);
    let mut sessao = match Pasta::nova(&l.pasta) {
        Ok(p) => Sessao::nova(p, isolamento),
        Err(e) => {
            let _ = escrever(&mut alvo, &envelope(Err(e)));
            std::process::exit(1);
        }
    };
    if l.resto[0] == "servir" {
        std::process::exit(i32::from(servir(sessao, &mut alvo).is_err()));
    }
    if l.resto[0] == "ia" {
        let resto: Vec<&str> = l.resto[1..].iter().map(String::as_str).collect();
        let r = ia_terminal::rodar(&mut sessao, &resto, l.saida.as_deref(), l.sobrescrever);
        let falhou = r.is_err();
        let _ = escrever(&mut alvo, &envelope(r));
        std::process::exit(i32::from(falhou));
    }
    if let ["visualizar", arquivo] = l.resto.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        let Some(saida_fkv) = l.saida.as_deref() else {
            eprintln!("falta --saida

{AJUDA}");
            std::process::exit(2);
        };
        let pasta = match Pasta::nova(&l.pasta) {
            Ok(p) => p,
            Err(e) => {
                let _ = escrever(&mut alvo, &envelope(Err(e)));
                std::process::exit(1);
            }
        };
        let r = fenkra_cli::visualizar::visualizar(
            &pasta,
            &fenkra_cli::visualizar::Pedido { arquivo, saida: saida_fkv, html: l.html.as_deref(), decimar: l.decimar, compactar: l.compactar, sobrescrever: l.sobrescrever },
        );
        let falhou = r.is_err();
        let _ = escrever(&mut alvo, &envelope(r));
        std::process::exit(i32::from(falhou));
    }
    let passos = match plano(&l) {
        Ok(p) => p,
        Err(m) => {
            eprintln!("{m}\n\n{AJUDA}");
            std::process::exit(2);
        }
    };
    let mut resposta = Ok(json!({ "api": API_VERSAO }));
    for (comando, args) in &passos {
        resposta = sessao.executar(comando, args);
        if resposta.is_err() {
            break;
        }
    }
    let falhou = resposta.is_err();
    let _ = escrever(&mut alvo, &envelope(resposta));
    std::process::exit(i32::from(falhou));
}
