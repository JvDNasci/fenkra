// SPDX-License-Identifier: LGPL-2.1-or-later
//! A lista fechada de ferramentas. Cada uma aponta para um comando de [`fenkra_cli::Sessao`]; o que
//! não está aqui o agente não alcança, mesmo que a sessão tenha o comando (`topologia` com caminho
//! livre, `reproduzir`).

use fenkra_cli::topologia::SECOES;
use fenkra_cli::ErroApi;
use serde_json::{json, Value};

pub struct Ferramenta {
    pub nome: &'static str,
    pub(crate) titulo: &'static str,
    pub(crate) descricao: &'static str,
    pub comando: &'static str,
    /// devolve dado lido de um STEP: exige o aceite da pessoa
    pub le_step: bool,
    /// não muda modelo nem arquivo
    pub(crate) somente_leitura: bool,
    pub(crate) esquema: fn() -> Value,
    pub traduzir: fn(&Value) -> Result<Value, ErroApi>,
}

impl Ferramenta {
    pub fn json(&self) -> Value {
        json!({
            "name": self.nome, "title": self.titulo, "description": self.descricao, "inputSchema": (self.esquema)(),
            "annotations": { "readOnlyHint": self.somente_leitura, "destructiveHint": false, "openWorldHint": false },
        })
    }
}

fn igual(a: &Value) -> Result<Value, ErroApi> {
    Ok(a.clone())
}

fn sem_args() -> Value {
    json!({ "type": "object", "additionalProperties": false, "properties": {} })
}

fn e_entre() -> Value {
    json!({ "type": "array", "description": "cotas entre pontos por identificador, como eixo:Pilar A, chumbador:Base#1, furo:Furos#2, inicio:Viga#1, canto:Placa#3, ponto:Esboço 1#12; na montagem o componente vem antes do objeto: furo:Placa A/Furos#1", "items": { "type": "object", "properties": { "de": { "type": "string" }, "para": { "type": "string" }, "tipo": { "enum": ["horizontal", "vertical", "alinhada"] }, "vista": { "enum": ["frente", "superior", "lateral", "isometrica", "planificada", "auxiliar"] } }, "required": ["de", "para"] } })
}

fn e_cotar() -> Value {
    json!({ "type": "object", "additionalProperties": false, "properties": { "entre": e_entre(), "listar": { "type": "boolean", "description": "devolve os identificadores de pontos da peça, sem mudar a folha" } } })
}

fn objeto(propriedades: Value, exigidos: &[&str]) -> Value {
    json!({ "type": "object", "properties": propriedades, "required": exigidos })
}

/// Valor de cota: número em mm ou expressão com parâmetros.
fn valor(descricao: &str) -> Value {
    json!({ "type": ["string", "number"], "description": descricao })
}

fn identificacao() -> Value {
    json!({ "id": { "type": "string", "description": "id do item; ausente, o servidor cria" }, "nome": { "type": "string" } })
}

fn juntar(mut a: Value, b: Value) -> Value {
    if let (Some(x), Some(y)) = (a.as_object_mut(), b.as_object()) {
        x.extend(y.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
    a
}

fn termino() -> Value {
    json!({ "type": "object", "description": "tipo: cego e simetrico (distancia), dois_lados (a, b), atravessar, ate_plano (plano), ate_proxima, ate_ultima" })
}

fn plano() -> Value {
    json!({ "description": "\"XY\", \"XZ\", \"YZ\" ou {\"referencia\": id de criar_plano}. Eixos do esboço: XY usa x=X, y=Y, normal +Z; XZ usa x=X, y=Z, normal -Y; YZ usa x=Y, y=Z, normal +X" })
}

fn arestas() -> Value {
    json!({ "description": "\"todas\", {\"geradas_por\": id} ou lista de pontos [x, y, z], um sobre cada aresta (o meio, nunca um vértice)" })
}

fn arquivo_e_sobrescrever(descricao: &str) -> Value {
    objeto(
        json!({ "arquivo": { "type": "string", "description": descricao }, "sobrescrever": { "type": "boolean", "description": "true troca um arquivo que já existe; sem isto, ele é recusado" } }),
        &["arquivo"],
    )
}

fn e_ver() -> Value {
    objeto(
        json!({
            "vista": { "enum": ["frente", "tras", "topo", "base", "esquerda", "direita", "iso", "iso_tras", "todas"], "description": "padrão iso; iso_tras olha do canto oposto; todas junta frente, topo, direita e iso" },
            "corte": {
                "type": "object",
                "description": "tira a metade da peça de um lado do plano eixo = posição",
                "properties": {
                    "eixo": { "enum": ["x", "y", "z"] },
                    "posicao": { "type": "number", "description": "mm" },
                    "lado": { "enum": ["menor", "maior"], "description": "qual metade fica; padrão menor" }
                },
                "required": ["eixo", "posicao"]
            },
            "zoom": { "type": "number", "description": "1 enquadra a peça; de 0,1 a 50" },
            "centro": { "type": "array", "items": { "type": "number" }, "description": "ponto [x, y, z] em mm no meio da imagem, para aproximar de um detalhe" },
            "montagem": { "type": "boolean", "description": "desenha a montagem em edição" },
            "largura": { "type": "integer", "description": "pixels, de 64 a 2400; padrão 800" },
            "altura": { "type": "integer", "description": "pixels, de 64 a 2400; padrão 600" },
            "arestas": { "type": "boolean", "description": "desenha as arestas; padrão verdadeiro" },
            "fundo": { "enum": ["claro", "escuro"] }
        }),
        &[],
    )
}

/// `ver` nunca grava arquivo pelo MCP: a imagem volta na resposta.
fn t_ver(a: &Value) -> Result<Value, ErroApi> {
    let mut a = a.clone();
    if let Some(o) = a.as_object_mut() {
        o.remove("saida");
        o.remove("sobrescrever");
    }
    Ok(a)
}

fn e_salvar() -> Value {
    arquivo_e_sobrescrever("caminho .fkx ou .fkp relativo à pasta do projeto")
}

fn e_exportar() -> Value {
    arquivo_e_sobrescrever("caminho .step ou .stp relativo à pasta do projeto")
}

fn t_exportar_step(a: &Value) -> Result<Value, ErroApi> {
    so_step(a["arquivo"].as_str().unwrap_or_default())?;
    Ok(a.clone())
}

fn e_exportar_arquivo() -> Value {
    objeto(
        json!({
            "arquivo": { "type": "string", "description": "destino relativo à pasta; a extensão escolhe: step, iges, brep, 3dm, stl, 3mf, obj, ply, amf, off, 3ds, glb, usdz, ifc, nc1 (perfis) ou dxf/dwg (chapa planificada)" },
            "sobrescrever": { "type": "boolean" },
            "montagem": { "type": "boolean", "description": "exporta a montagem em vez da peça" },
            "versao_dwg": { "enum": ["2018", "2000"] },
        }),
        &["arquivo"],
    )
}

fn e_custos() -> Value {
    objeto(
        json!({
            "modelo": { "type": "string", "description": "modelo de custo .json da pasta; sem ele, preços de exemplo" },
            "modelo_exemplo": { "type": "string", "description": "só grava um modelo de custo .json para preencher" },
            "quantidade": { "type": "integer", "description": "tamanho do lote de peças ou conjuntos; padrão 1" },
            "montagem": { "type": ["string", "boolean"], "description": "arquivo .fka, ou true para a montagem em edição" },
            "saida": { "type": "string", "description": "grava a conta em .csv" },
            "sobrescrever": { "type": "boolean" },
        }),
        &[],
    )
}

fn e_pacote_fabrica() -> Value {
    objeto(
        json!({
            "saida": { "type": "string", "description": "um .zip ou o nome de uma pasta, relativo à pasta do projeto" },
            "sobrescrever": { "type": "boolean" },
            "projeto": { "type": "boolean", "description": "usa o projeto da pasta (padrão quando não há peça nem montagem em edição)" },
            "montagem": { "type": "boolean", "description": "usa a montagem em edição" },
            "so_liberadas": { "type": "boolean", "description": "só peças liberadas, na revisão (padrão true, no projeto)" },
            "regra": { "type": "string", "description": "nome dos arquivos; padrão {codigo}_rev{rev}_{esp}_{material}_q{qtd}" },
            "gerar_com_faltas": { "type": "boolean", "description": "gera mesmo com pendências" },
        }),
        &["saida"],
    )
}

/// Campos comuns de `detalhar` e `criar_desenho`.
fn campos_da_folha() -> Value {
    json!({
        "peca": { "type": "string", "description": "arquivo .fkp, .fkx ou .fka da pasta; ausente, a peça ou montagem em edição" },
        "montagem": { "type": "boolean", "description": "desenha a montagem em edição" },
        "nome": { "type": "string" },
        "formato": { "enum": ["auto", "A4", "A3", "A2", "A1", "A0"] },
        "escala": { "type": ["string", "number"], "description": "\"1:5\", \"2:1\" ou auto" },
        "norma": { "enum": ["iso", "abnt", "ansi"], "description": "legenda" },
        "carimbo": { "type": "string", "description": "dxf, dwg ou fkfolha da pasta com o carimbo ou a folha a usar; a área dele fica reservada" },
        "campos": { "type": "object", "additionalProperties": { "type": "string" }, "description": "textos dos campos do carimbo, pelo nome que o campo tem nele" },
    })
}

fn e_criar_desenho() -> Value {
    objeto(campos_da_folha(), &[])
}

fn e_detalhar() -> Value {
    let mais = json!({
        "saida": { "type": ["string", "array"], "items": { "type": "string" }, "description": "um ou mais arquivos pdf, svg, dxf ou dwg" },
        "sobrescrever": { "type": "boolean" },
        "versao_dwg": { "enum": ["2018", "2000"] },
        "vistas": { "type": "array", "items": { "enum": ["frente", "superior", "lateral", "isometrica", "corte", "planificada", "auxiliar"] } },
        "corte": { "enum": ["vertical", "horizontal"] },
        "tabelas": { "type": "array", "items": { "enum": ["materiais", "corte", "solda", "dobras", "furos"] } },
        "cotas": { "type": "boolean" },
        "entre": e_entre(),
        "solda": { "type": "boolean", "description": "símbolos de solda" },
        "baloes": { "type": "boolean" },
        "interromper": { "type": "boolean", "description": "encurta peça comprida (vista interrompida); a cota continua com o comprimento real" },
        "cotas_em": { "enum": ["gerais", "cadeia", "base", "ordenada"], "description": "como cotar a frente pelas pontas e furos" },
    });
    objeto(juntar(campos_da_folha(), mais), &[])
}

fn e_vista() -> Value {
    objeto(json!({ "vista": { "enum": ["frente", "superior", "lateral", "isometrica", "corte", "planificada", "auxiliar"] }, "corte": { "enum": ["vertical", "horizontal"] } }), &["vista"])
}

fn e_verificar_soldas() -> Value {
    let mut e = e_soldas_proprios();
    let analise = e_analise();
    if let (Some(a), Some(p)) = (analise["properties"].as_object(), e["properties"].as_object_mut()) {
        for (k, v) in a {
            if k != "relatorio" && k != "sobrescrever" {
                p.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
    }
    e
}

fn e_soldas_proprios() -> Value {
    let v3 = |d: &str| json!({ "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3, "description": d });
    let barra = json!({ "type": "string", "description": "nome do comando da barra na árvore" });
    let linha = json!({ "type": "integer", "minimum": 1, "description": "número da linha do comando; ausente, todas" });
    objeto(
        json!({
            "fw": { "type": "number", "description": "resistência do metal da solda em MPa: 415 no eletrodo E60, 485 no E70 (padrão)" },
            "fy": { "type": "number", "description": "escoamento do metal base em MPa (padrão 250)" },
            "apoios": { "type": "array", "description": "apoios nos nós; ausente, os guardados na peça", "items": { "type": "object", "required": ["ponto"], "properties": { "ponto": v3("nó em mm"), "tipo": { "enum": ["engaste", "rotula"] } } } },
            "cargas": { "type": "array", "description": "forças nos nós, já majoradas; ausente, as guardadas na peça", "items": { "type": "object", "required": ["ponto", "forca"], "properties": { "ponto": v3("nó em mm"), "forca": v3("N") } } },
            "distribuidas": { "type": "array", "items": { "type": "object", "required": ["barra", "q"], "properties": { "barra": barra, "linha": linha, "q": v3("N/mm") } } },
            "articuladas": { "type": "array", "description": "pontas de barra com giro livre", "items": { "type": "object", "required": ["barra"], "properties": { "barra": barra, "linha": linha, "ponta": { "enum": ["inicio", "fim", "ambas"] } } } },
            "peso_proprio": { "type": "boolean" }
        }),
        &[],
    )
}

fn e_rebites() -> Value {
    let n = |d: &str| json!({ "type": "number", "description": d });
    let t = |d: &str| json!({ "type": "string", "description": d });
    objeto(
        json!({
            "familia": { "enum": ["an470", "an426"], "description": "an470 cabeça universal (padrão); an426 escareada" },
            "tamanho": t("designação na biblioteca, por exemplo AN470-4"),
            "rebite": t("liga: 2117 (padrão), 5056, 2017-T3 ou 2024-T31"),
            "chapa": t("liga e têmpera: 2024-T3, 2024-T3 Alclad, 5052-H32, 5052-H34, 6061-T4, 6061-T6, 7075-T6"),
            "espessura": n("mm, a chapa mais fina"),
            "planos": n("1 = duas chapas (padrão); 2 = três"),
            "quantidade": n("rebites que dividem a carga"),
            "borda": n("mm do centro do furo à borda, no sentido da carga"),
            "passo": n("mm entre centros, atravessado à carga"),
            "na_fila": n("rebites na primeira fila; 0 = todos"),
            "carga": n("cisalhamento na junta, N, sem majorar"),
            "tracao": n("N puxando os rebites")
        }),
        &["tamanho", "chapa", "espessura", "quantidade", "borda", "passo", "carga"],
    )
}

fn e_tabela() -> Value {
    objeto(json!({ "tabela": { "enum": ["materiais", "corte", "solda", "dobras", "furos"] } }), &["tabela"])
}

fn e_exportar_desenho() -> Value {
    let mut e = arquivo_e_sobrescrever("caminho .pdf, .svg, .dxf ou .dwg (DWG nativo) relativo à pasta do projeto");
    e["properties"]["versao_dwg"] = json!({ "enum": ["2018", "2000"] });
    e
}

fn e_salvar_desenho() -> Value {
    arquivo_e_sobrescrever("caminho .fkd (desenho que o aplicativo abre) relativo à pasta do projeto")
}

fn e_ajuda() -> Value {
    objeto(json!({ "comando": { "type": "string", "description": "nome do comando da sessão; ausente, lista todos" } }), &[])
}

fn e_consultar() -> Value {
    objeto(
        json!({
            "arquivo": { "type": "string", "description": "STEP dentro da pasta do projeto" },
            "secoes": { "type": "array", "items": { "enum": SECOES }, "description": "ausente, vêm todas" },
            "limite": { "type": "integer", "description": "máximo de faces e arestas devolvidas" },
        }),
        &["arquivo"],
    )
}

fn e_topologia() -> Value {
    objeto(
        json!({ "secoes": { "type": "array", "items": { "enum": SECOES } }, "limite": { "type": "integer" } }),
        &[],
    )
}

fn e_nova() -> Value {
    objeto(json!({ "nome": { "type": "string" } }), &[])
}

fn e_abrir() -> Value {
    objeto(
        json!({ "arquivo": { "type": "string", "description": "peça .fkx ou .fkp dentro da pasta do projeto" } }),
        &["arquivo"],
    )
}

fn e_parametro() -> Value {
    objeto(
        json!({ "nome": { "type": "string" }, "expressao": valor("número ou expressão"), "grandeza": { "enum": ["comprimento", "angulo", "numero"] }, "publicado": { "type": "boolean", "description": "true deixa outras peças e a montagem seguirem este valor (vincular)" } }),
        &["nome", "expressao"],
    )
}

fn e_plano() -> Value {
    objeto(
        juntar(
            identificacao(),
            json!({
                "base": plano(),
                "deslocamento": valor("distância ao longo da normal da base"),
                "angulo": valor("graus em torno de `eixo`, a partir da base; no lugar do deslocamento"),
                "eixo": { "description": "com `angulo`: X, Y, Z, {origem, direcao}, {aresta: [x,y,z]} ou {referencia}" },
                "face": { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3, "description": "ponto sobre uma face plana da peça (aba inclinada): o plano nasce nela, com a origem neste ponto, e segue a face. No lugar dos outros campos" },
                "x": { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3, "description": "com `face`: direção do eixo x do esboço" },
            }),
        ),
        &[],
    )
}

fn e_esboco() -> Value {
    let propriedades = json!({
        "plano": plano(),
        "pontos": { "type": "array", "description": "{id, x, y, fixo?}. Curvas que dividem um ponto usam o mesmo id: é assim que o perfil fecha" },
        "curvas": { "type": "array", "description": "{id, construcao?, geometria}, com geometria.tipo reta (a, b), circulo (centro, raio), arco (centro, inicio, fim, anti-horário), ponto (ponto), spline (pontos)" },
        "restricoes": { "type": "array", "description": "{tipo, entidades, valor?}. Cotas: comprimento, raio, diametro, distancia, distancia_x, distancia_y, angulo. Geométricas: horizontal, vertical, coincidente, paralela, perpendicular, igual, tangente, concentrica" },
    });
    objeto(
        juntar(identificacao(), propriedades),
        &["plano", "pontos", "curvas"],
    )
}

fn e_extrudar() -> Value {
    let propriedades = json!({
        "esboco": { "type": "string" }, "operacao": { "enum": ["unir", "cortar", "intersectar"] }, "termino": termino(),
        "inverter": { "type": "boolean", "description": "troca o sentido. Sem isto, unir e intersectar vão a favor da normal do plano do esboço e cortar vai contra ela: num corte feito no plano da base da peça, use true" },
        "texto": { "type": "object", "description": "texto no lugar do perfil: texto, fonte (plex, plex_negrito, barlow, mono), altura (mm, da maiúscula), u, v, angulo. operacao cortar grava; unir faz relevo" },
        "regioes": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 }, "description": "só com contornos que se cruzam ou se encaixam: um ponto [u, v] dentro de cada região a extrudar; sem isto vale o perfil inteiro" },
    });
    objeto(
        juntar(identificacao(), propriedades),
        &["esboco", "operacao", "termino"],
    )
}

fn e_furar() -> Value {
    let propriedades = json!({
        "esboco": { "type": "string", "description": "esboço com um ponto em cada centro; o furo entra contra a normal do plano" },
        "diametro": valor("diâmetro em mm"), "termino": termino(), "inverter": { "type": "boolean" },
        "forma": { "type": "object", "description": "tipo: simples (padrão), rebaixado (diametro, profundidade), escareado (diametro, angulo), contrafurado (diametro, profundidade, angulo). Com tamanho, as medidas podem ser omitidas" },
        "tamanho": { "type": "string", "description": "rosca de referência (ex.: M6): preenche as medidas; dispensa diametro" },
        "folga": { "type": "string", "description": "fino, normal (padrão) ou folgado" },
        "cabeca": { "type": "string", "description": "allen (padrão) ou sextavada. Na sextavada o diâmetro do rebaixo é sugestão, não norma: confira o diâmetro da sua chave soquete" },
        "norma": { "type": "string", "description": "padrão: ISO métrica grossa" },
    });
    objeto(
        juntar(identificacao(), propriedades),
        &["esboco", "termino"],
    )
}

fn e_filetar() -> Value {
    objeto(
        juntar(
            identificacao(),
            json!({ "raio": valor("raio em mm"), "arestas": arestas(), "manter": { "type": "boolean", "description": "contorna furos e ressaltos no caminho do filete" } }),
        ),
        &["raio", "arestas"],
    )
}

fn e_chanfrar() -> Value {
    objeto(
        juntar(
            identificacao(),
            json!({ "distancia": valor("distância em mm"), "arestas": arestas() }),
        ),
        &["distancia", "arestas"],
    )
}

fn e_comparar() -> Value {
    objeto(
        json!({
            "alvo": { "type": "string", "description": "STEP alvo dentro da pasta do projeto" },
            "tolerancias": { "type": "object", "description": "opcional: volume, area, centroide, caixa, inercia, distancia, furo_diametro, furo_posicao" },
        }),
        &["alvo"],
    )
}

/// Argumentos de cota podem vir como número: o `.fkx` só aceita texto.
fn cotas_em_texto(a: &Value, chaves: &[&str]) -> Result<Value, ErroApi> {
    let mut v = a.clone();
    for c in chaves {
        if let Some(n) = v[*c].as_f64() {
            v[*c] = json!(n.to_string());
        }
    }
    Ok(v)
}

fn t_furo(a: &Value) -> Result<Value, ErroApi> {
    cotas_em_texto(a, &["diametro"])
}

fn t_filete(a: &Value) -> Result<Value, ErroApi> {
    cotas_em_texto(a, &["raio"])
}

fn t_chanfro(a: &Value) -> Result<Value, ErroApi> {
    cotas_em_texto(a, &["distancia"])
}

/// A consulta recebe só STEP: esta porta não vira leitor de outro arquivo do projeto.
fn t_consultar(a: &Value) -> Result<Value, ErroApi> {
    so_step(a["arquivo"].as_str().unwrap_or_default())?;
    Ok(a.clone())
}

fn t_comparar(a: &Value) -> Result<Value, ErroApi> {
    so_step(a["alvo"].as_str().unwrap_or_default())?;
    let mut v = json!({ "alvo": a["alvo"] });
    if !a["tolerancias"].is_null() {
        v["tolerancias"] = a["tolerancias"].clone();
    }
    Ok(v)
}

fn t_topologia(a: &Value) -> Result<Value, ErroApi> {
    if !a["arquivo"].is_null() {
        return Err(ErroApi::argumento(
            "topologia_modelo só consulta a peça em edição; para um STEP, use consultar_step",
        ));
    }
    Ok(a.clone())
}

fn so_step(arquivo: &str) -> Result<(), ErroApi> {
    let a = arquivo.to_ascii_lowercase();
    if a.ends_with(".step") || a.ends_with(".stp") {
        Ok(())
    } else {
        Err(ErroApi::novo("formato", "informe um arquivo .step ou .stp"))
    }
}

const fn leitura(
    nome: &'static str,
    titulo: &'static str,
    descricao: &'static str,
    comando: &'static str,
    esquema: fn() -> Value,
    traduzir: fn(&Value) -> Result<Value, ErroApi>,
) -> Ferramenta {
    Ferramenta {
        nome,
        titulo,
        descricao,
        comando,
        le_step: false,
        somente_leitura: true,
        esquema,
        traduzir,
    }
}

const fn edicao(
    nome: &'static str,
    titulo: &'static str,
    descricao: &'static str,
    comando: &'static str,
    esquema: fn() -> Value,
    traduzir: fn(&Value) -> Result<Value, ErroApi>,
) -> Ferramenta {
    Ferramenta {
        nome,
        titulo,
        descricao,
        comando,
        le_step: false,
        somente_leitura: false,
        esquema,
        traduzir,
    }
}

fn e_selecionar() -> Value {
    objeto(
        json!({
            "descricao": { "type": "string", "description": "o pedido em palavras: \"face superior\", \"aresta mais longa\", \"maior face\", \"arestas da face de cima\", \"furos de 8 mm\", \"círculos de raio 4\", \"as 2 arestas mais curtas da frente\". Vira os campos abaixo; um campo informado junto manda sobre ela" },
            "alvo": { "enum": ["arestas", "faces"], "description": "padrão arestas" },
            "lado": { "description": "topo, base, frente, tras, esquerda, direita ou uma normal [x, y, z]: fica com as faces planas que olham para lá (e as arestas delas)" },
            "extrema": { "type": "boolean", "description": "padrão verdadeiro: só a camada mais afastada daquele lado (a face de cima, não os degraus)" },
            "tipo": { "type": "string", "description": "arestas: reta, circulo, arco, elipse; faces: plano, cilindro, cone, esfera, toro, livre" },
            "raio": { "type": "number", "description": "mm; filtra círculos, arcos e cilindros pelo raio" },
            "perto": { "description": "ponto [x, y, z]: fica com o que estiver mais perto dele (o meio da aresta, um ponto da face)" },
            "ordem": { "enum": ["maior", "menor"], "description": "ordena por comprimento (arestas) ou área (faces) e fica com as `quantas` primeiras; empates vêm todos" },
            "quantas": { "type": "integer", "description": "com `perto` ou `ordem`, quantas devolver; padrão 1" },
        }),
        &[],
    )
}

fn e_topologia_sem_secoes() -> Value {
    sem_args()
}

fn e_escada() -> Value {
    objeto(
        json!({
            "modo": { "enum": ["escada", "guarda"], "description": "escada com degraus e guarda-corpo, ou guarda-corpo ao longo de uma borda" },
            "altura": valor("desnível da escada, mm (aceita parâmetro)"), "largura": valor("largura útil, mm"),
            "tipo": { "enum": ["com_espelho", "sem_espelho"] }, "origem": { "type": "array", "description": "[x, y, z] da frente do primeiro degrau; números ou expressões" },
            "chegada": { "type": "array", "description": "[x, y, z] do último bocel; no lugar de origem, e acompanha a altura" },
            "giro": valor("giro em torno de Z, graus: 0 sobe para +Y"), "descanso": valor("comprimento do descanso, mm"), "piso": valor("profundidade do degrau, mm"), "espelho_max": valor("altura máxima entre degraus, mm"),
            "borda": { "type": "array", "description": "modo guarda: pontos [x, y, z] do piso, em sequência" }, "fora_direita": { "type": "boolean", "description": "lado de fora da borda" },
            "guarda": { "type": "boolean" }, "guarda_altura": valor("mm, padrão 1100"), "intermediario": valor("mm, padrão 700"), "rodape": valor("mm, padrão 200"), "vao_montantes": valor("mm, padrão 1500"),
            "somente": { "enum": ["estrutura", "guarda"], "description": "escada: só longarinas e degraus, ou só o guarda-corpo dela (para aparar a estrutura entre um e outro)" },
            "prefixo": { "type": "string", "description": "começo do nome dos membros criados" }, "sobra_rodape": valor("mm que o rodapé passa de cada ponta, para aparar na vertical"), "montante": valor("montantes em tubo quadrado deste lado, parede 2 (ausente = tubo redondo 33,7)"), "material": { "type": "string", "description": "material dos membros; vazio = o da peça" },
        }),
        &["modo"],
    )
}

fn e_juntas() -> Value {
    objeto(
        json!({
            "de": { "description": "nome (ou começo do nome) dos membros que chegam" },
            "em": { "description": "nome dos membros que recebem; ausente = pé sobre a chapa de base" },
            "perna": valor("perna do filete, mm"), "prefixo": { "type": "string" },
        }),
        &["de"],
    )
}

fn e_editar_membros() -> Value {
    objeto(
        json!({
            "membros": { "description": "nome (ou começo do nome) dos membros a mudar" },
            "designacao": { "type": "string", "description": "tamanho do perfil no catálogo" }, "familia": { "type": "string" },
            "angulo": valor("rotação da seção, graus"), "espelhar": { "type": "boolean" },
            "ancoragem": { "type": "integer", "minimum": 0, "maximum": 9 },
            "canto": { "enum": ["nenhum", "meia_esquadria", "aparar", "encaixe"] },
            "folga": valor("folga de solda, mm"),
            "corte": { "enum": ["booleana", "normal"] },
            "parede": { "enum": ["auto", "externa", "interna", "media"] },
            "face": { "enum": ["externa", "meio", "interna"] },
            "rasgo": { "enum": ["nenhum", "externo", "interno", "externo_menos_parede"] },
            "ordem": { "type": "integer", "minimum": 0, "maximum": 99, "description": "ordem de montagem no nó; menor é montado antes, 0 sem número" },
        }),
        &["membros"],
    )
}

fn e_analise() -> Value {
    objeto(
        json!({
            "piso": { "description": "membros que recebem a carga do piso" },
            "carga_piso": valor("sobrecarga, kN/m²; ausente usa o parâmetro carga_piso"), "permanente": valor("piso e acessórios, kN/m²"),
            "fora": { "description": "membros que não entram no modelo de barras (guarda-corpo, degraus)" },
            "apoios": { "type": "array", "description": "pontos [x, y, z]; ausente = placa de base, pé de pilar e pé de escada, articulados (sem nenhum, os nós mais baixos); a resposta lista os adotados" },
            "escada": { "description": "membros da escada: ligam-se ao resto onde encostam" }, "guarda": { "description": "membros do guarda-corpo: ligam-se onde encostam e nunca viram apoio; exige travessao_superior" },
            "travessao_superior": { "description": "membros que recebem a carga do guarda-corpo, para fora e para dentro" },
            "guarda_horizontal": valor("kN/m no travessão superior; a NR-12 não dá o valor, 0 = não aplicar"), "guarda_vertical": valor("kN/m para baixo no travessão superior; 0 = não aplicar"),
            "guarda_pontual_horizontal": valor("N, na pior posição do travessão"), "guarda_pontual_vertical": valor("N para baixo, na pior posição"),
            "degraus": { "description": "membros que são degraus" }, "degrau_carga": valor("kN/m em cada degrau"), "degrau_pontual": valor("N no meio de um degrau por vez"),
            "plataforma_horizontal": valor("força horizontal total na plataforma (membros de piso), N, nos sentidos ±X e ±Y"),
            "deixar_soltas": { "type": "boolean", "description": "deixa de fora, com aviso, barra sem caminho até um apoio e sem carga" },
            "fy": valor("MPa, padrão 250"), "k": valor("coeficiente de flambagem, padrão 1"), "gama_g": valor("padrão 1,25"), "gama_q": valor("padrão 1,5"), "flecha_limite": valor("vão/flecha mínimo, padrão 350"),
            "relatorio": { "type": "string", "description": "arquivo .json ou .txt" }, "sobrescrever": { "type": "boolean" },
        }),
        &[],
    )
}

fn e_interferencias() -> Value {
    objeto(json!({ "tolerancia": { "type": "number", "description": "volume em comum ignorado, mm³" } }), &[])
}

fn e_verificar() -> Value {
    objeto(
        json!({
            "requisitos": {
                "type": "array",
                "description": "somam-se aos que a peça declara. Cada um: {nome, tipo, ...}. massa (min, max em kg); furos (diametro, quantidade, tol); folga (min em mm entre corpos); sem_interferencia (tol em mm³); caixa (max [x, y, z] em mm); propagacao (parametro, valor, medida: volume, caixa_x, caixa_y, caixa_z ou massa; esperado e tol opcionais)",
                "items": { "type": "object", "required": ["nome", "tipo"] }
            }
        }),
        &[],
    )
}

fn e_biblioteca() -> Value {
    objeto(
        json!({
            "busca": { "type": "string", "description": "filtra as famílias por nome, norma ou id" },
            "familia": { "type": "string", "description": "id da família: traz os tamanhos com medidas e furo de passagem" },
            "tamanho": { "type": "string", "description": "designação, como M6" },
            "furo": { "type": "number", "description": "mm: diz quais tamanhos da família passam num furo deste diâmetro" },
        }),
        &[],
    )
}

fn e_chapa() -> Value {
    objeto(
        json!({
            "espessura": valor("mm"), "raio": valor("raio interno de dobra padrão, mm"), "fator_k": valor("posição da linha neutra: 0 face interna, 0,5 meio"),
            "planificada": { "type": "boolean", "description": "true mostra e mede a peça desdobrada" },
            "material": { "type": "string" },
            "metodo": { "enum": ["fator_k", "deducao", "tolerancia"], "description": "compensação da dobra; com deducao ou tolerancia, informe `compensacao` (mm a 90°)" },
            "compensacao": valor("dedução ou tolerância de dobra a 90°, mm"),
            "alivio": valor("largura padrão do alívio de dobra"), "alivio_forma": { "enum": ["retangular", "redondo", "rasgo"] },
            "canto": valor("tamanho padrão do alívio de canto"),
        }),
        &[],
    )
}

fn componente_ref(descricao: &str) -> Value {
    json!({
        "type": "object", "description": descricao,
        "properties": {
            "componente": { "type": "string", "description": "id do componente" },
            "face": { "type": "array", "items": { "type": "number" }, "description": "ponto [x, y, z] no mundo sobre a face, na posição atual do componente: face plana vira plano, cilíndrica vira eixo" },
            "plano": { "enum": ["XY", "XZ", "YZ"], "description": "plano da origem da peça" },
            "eixo": { "enum": ["X", "Y", "Z"], "description": "eixo da origem da peça" },
            "ponto": { "type": "array", "items": { "type": "number" }, "description": "ponto [x, y, z] no mundo, preso ao componente" },
        },
        "required": ["componente"],
    })
}

fn e_abrir_montagem() -> Value {
    objeto(json!({ "arquivo": { "type": "string", "description": "montagem .fka na raiz da pasta do projeto" } }), &["arquivo"])
}

/// Faixa de cada grau de liberdade de uma junta.
fn limites() -> Value {
    let faixa = |d: &str| json!({ "type": ["array", "null"], "items": { "type": ["number", "null"] }, "minItems": 2, "maxItems": 2, "description": d });
    json!({
        "type": "object", "additionalProperties": false, "description": "só os graus que a junta tem",
        "properties": { "giro": faixa("[mínimo, máximo] em graus"), "curso": faixa("[mínimo, máximo] em mm"), "curso_x": faixa("planar, mm"), "curso_y": faixa("planar, mm"), "inclinacao": faixa("esférica, graus"), "trajeto": faixa("mm sobre a curva") },
    })
}

fn e_criar_junta() -> Value {
    objeto(
        json!({
            "id": { "type": "string" }, "nome": { "type": "string" },
            "tipo": { "enum": ["revolucao", "prismatica", "cilindrica", "parafuso", "esferica", "planar", "rigida"] },
            "a": componente_ref("elemento do primeiro componente: a face cilíndrica do furo ou um eixo dá o eixo da junta"), "b": componente_ref("elemento do segundo componente, o que se move"),
            "passo": valor("parafuso: avanço em mm por volta"),
            "limites": limites(),
        }),
        &["tipo", "a", "b"],
    )
}

fn e_limitar_junta() -> Value {
    objeto(json!({ "junta": { "type": "string", "description": "id da junta" }, "limites": limites() }), &["junta", "limites"])
}

fn grau() -> Value {
    json!({ "enum": ["giro", "curso", "curso_x", "curso_y", "trajeto"], "description": "ausente, o primeiro grau da junta" })
}

fn e_mover_junta() -> Value {
    objeto(json!({ "junta": { "type": "string" }, "grau": grau(), "valor": valor("graus ou mm, a partir da posição em que a junta foi criada") }), &["junta", "valor"])
}

fn e_acoplar() -> Value {
    objeto(
        json!({ "id": { "type": "string" }, "tipo": { "enum": ["engrenagem", "pinhao_cremalheira", "cabo"] }, "a": { "type": "string", "description": "junta motora" }, "b": { "type": "string", "description": "junta movida" }, "razao": valor("engrenagem: -z1/z2; pinhão: mm por volta; cabo: curso de b por curso de a") }),
        &["tipo", "a", "b", "razao"],
    )
}

fn e_simular_mecanismo() -> Value {
    let lista = |props: Value, obrig: &[&str], d: &str| json!({ "type": "array", "description": d, "items": objeto(props, obrig) });
    let giro_curso = || json!({ "enum": ["giro", "curso"], "description": "ausente, o primeiro da junta" });
    objeto(
        json!({
            "duracao": { "type": "number", "description": "segundos; padrão 1, até 60" },
            "quadros": { "type": "integer", "description": "instantes na resposta; padrão 10, até 200" },
            "passo": { "type": "number", "description": "passo da conta em s; padrão 0,0005. Repita com a metade: se o resultado não muda, está bom" },
            "gravidade": { "type": "array", "items": { "type": "number" }, "description": "[x, y, z] em m/s²; padrão [0, 0, -9.80665]" },
            "comandos": lista(json!({ "junta": { "type": "string" }, "grau": giro_curso(), "lei": { "type": "string", "description": "graus ou mm em função de t (s), a partir da criação da junta: 360*t" } }), &["junta", "lei"], "motores: a resposta traz em `comando` o torque ou a força que cada um faz"),
            "esforcos": lista(json!({ "junta": { "type": "string" }, "grau": giro_curso(), "valor": valor("N·m no giro, N no curso; aceita t, q (posição) e v (velocidade): -0.5*q é mola, -0.1*v é amortecedor") }), &["junta", "valor"], "torque ou força aplicados numa junta"),
            "forcas": lista(json!({ "componente": { "type": "string" }, "ponto": { "type": "array", "items": { "type": "number" }, "description": "mm, no sistema da peça" }, "forca": { "type": "array", "items": valor("N, no mundo; aceita t") } }), &["componente", "ponto", "forca"], "força num ponto da peça"),
            "atritos": lista(json!({ "junta": { "type": "string" }, "mi": { "type": "number" }, "raio": { "type": "number", "description": "mm: raio do pino ou da rampa; sem uso na prismática" } }), &["junta", "mi"], "atrito dentro da junta"),
            "contatos": lista(json!({ "a": { "type": "string" }, "b": { "type": "string" }, "atrito": { "type": "number" }, "restituicao": { "type": "number", "description": "0 não quica, 1 quica tudo" } }), &["a", "b"], "pares de componentes que se empurram; sem isto as peças se atravessam"),
            "inicio": lista(json!({ "junta": { "type": "string" }, "grau": giro_curso(), "velocidade": { "type": "number", "description": "graus/s ou mm/s" } }), &["junta", "velocidade"], "velocidade de partida"),
            "segurar": lista(json!({ "junta": { "type": "string" }, "grau": giro_curso() }), &["junta"], "em vez de simular, calcula o equilíbrio parado e o esforço que segura estas juntas (lista vazia: nenhuma)"),
        }),
        &[],
    )
}

fn e_tensao_no_mecanismo() -> Value {
    let mut v = e_simular_mecanismo();
    if let Some(p) = v["properties"].as_object_mut() {
        p.remove("segurar");
        p.insert("componente".into(), json!({ "type": "string", "description": "peça móvel a calcular" }));
        p.insert("elemento".into(), json!({ "type": "number", "description": "lado do elemento em mm; ausente, sai de `elementos`" }));
        p.insert("elementos".into(), json!({ "type": "integer", "description": "quantos elementos, mais ou menos; padrão 8000. Repita com mais: se a tensão não muda, está bom" }));
        p.insert("arquivo".into(), json!({ "type": "string", "description": "grava a superfície deformada com a tensão em .ply" }));
        p.insert("sobrescrever".into(), json!({ "type": "boolean" }));
    }
    v["required"] = json!(["componente"]);
    v
}

fn item_da_pilha() -> Value {
    json!({ "type": "array", "description": "arruelas e porcas na ordem, por família da biblioteca: [\"iso7089\", \"iso4032\"]; lista vazia não põe nada", "items": { "anyOf": [{ "type": "string" }, objeto(json!({ "familia": { "type": "string" }, "tamanho": { "type": "string" } }), &["familia"])] } })
}

fn e_criar_prendedores() -> Value {
    let t = |d: &str| json!({ "type": "string", "description": d });
    let n = |d: &str| json!({ "type": "number", "description": d });
    let p3 = |d: &str| json!({ "type": "array", "items": { "type": "number" }, "description": d });
    objeto(
        json!({
            "id": t("nome do conjunto; o de um que já existe troca só o que vier no pedido"),
            "nome": t("como aparece na árvore"),
            "familia": t("parafuso ou rebite da biblioteca: iso4762 (padrão), iso4017, iso4014, an470, an426…"),
            "tamanho": t("M8, AN470-4; ausente, sai do diâmetro do furo"),
            "comprimento": { "description": "mm; ausente ou \"auto\", o da norma que atravessa as peças", "anyOf": [{ "type": "number" }, { "enum": ["auto"] }] },
            "superior": item_da_pilha(),
            "inferior": item_da_pilha(),
            "componentes": { "type": "array", "items": { "type": "string" }, "description": "só os furos destas peças; ausente, todos os furos livres" },
            "furos": { "type": "array", "items": p3("ponto no eixo do furo, no mundo"), "description": "escolhe os furos por um ponto no eixo de cada um" },
            "pontos": { "type": "array", "description": "onde não há furo desenhado", "items": objeto(json!({ "componente": t("peça em que a cabeça assenta"), "ponto": p3("no mundo"), "sentido": p3("da cabeça para dentro do material") }), &["componente", "ponto", "sentido"]) },
            "folga": n("furo de passagem: 0 fina, 1 média (padrão), 2 folgada"),
            "classe": t("8.8, 10.9, A2-70; no rebite, a liga: 2117, 5056, 2017-T3, 2024-T31"),
            "aperto": n("força de aperto por parafuso, N"),
            "atrito": n("coeficiente entre as chapas, para conferir o escorregamento"),
        }),
        &[],
    )
}

fn e_verificar_prendedores() -> Value {
    let mut v = e_simular_mecanismo();
    if let Some(p) = v["properties"].as_object_mut() {
        p.remove("segurar");
        let n = |d: &str| json!({ "type": "number", "description": d });
        let p3 = |d: &str| json!({ "type": "array", "items": { "type": "number" }, "description": d });
        let mais = json!({
            "conjunto": { "type": "string", "description": "id do conjunto ou da fileira; dispensado quando há um só" },
            "cargas": { "type": "array", "description": "cargas de fora, somadas ao peso", "items": objeto(json!({ "componente": { "type": "string" }, "ponto": p3("mm, no mundo"), "forca": p3("N, no mundo"), "momento": p3("N·m, no mundo") }), &["componente", "ponto"]) },
            "so_carga": { "type": "boolean", "description": "usa só as `cargas`, sem peso nem equilíbrio do resto: é a saída quando a carga tem mais de um caminho até o apoio" },
            "classe": { "type": "string", "description": "classe do parafuso ou liga do rebite no lugar da que está na montagem" },
            "aperto": n("N por parafuso"),
            "atrito": n("entre as chapas"),
            "chapas": { "type": "object", "description": "por id de componente, o material no lugar do da peça ou a tensão de ruptura", "additionalProperties": objeto(json!({ "material": { "type": "string", "description": "ASTM A36, Aço 1020, 2024-T3, 6061-T6…" }, "fu": n("MPa") }), &[]) },
            "majoracao": n("fator sobre a carga dada; padrão 1,5. No rebite o fator é sempre 1,5"),
        });
        if let Value::Object(m) = mais {
            p.extend(m);
        }
        p.insert("duracao".into(), json!({ "type": "number", "description": "segundos de movimento; ausente e sem comandos nem contatos, só o repouso" }));
        p.insert("quadros".into(), json!({ "type": "integer", "description": "instantes conferidos; padrão 50, até 200" }));
    }
    v
}

fn e_quatro_barras() -> Value {
    let mm = |d: &str| json!({ "type": "number", "description": d });
    let mut v = objeto(
        json!({
            "acao": { "enum": ["estudar", "criar"], "description": "padrão estudar" },
            "barras": { "enum": [4, 5], "description": "padrão 4; 5 tem duas manivelas com motor" },
            "medidas": {
                "description": "mm; dispensa o sorteio. {manivela, acoplador, balancim, base}, ou {manivela_1, barra_1, barra_2, manivela_2, base}, ou a lista nessa ordem",
                "anyOf": [{ "type": "array", "items": { "type": "number" } }, { "type": "object", "additionalProperties": { "type": "number" } }],
            },
            "pares": { "type": "array", "items": { "type": "array", "items": { "type": "number" } }, "description": "três [entrada, saida] em graus, a partir da linha da base: acha as barras que passam pelos três" },
            "curso": mm("graus que a saída deve varrer; vazio aceita qualquer um"),
            "razao_tempo": mm("tempo de ida sobre o de volta, com o motor em velocidade constante; 1 é igual"),
            "transmissao_minima": mm("menor ângulo de transmissão em graus; padrão 40"),
            "faixa": { "type": "array", "items": { "type": "number" }, "description": "[menor, maior] barra em múltiplos da base; padrão [0.1, 2]" },
            "base": mm("distância entre os dois eixos fixos em mm; padrão 100"),
            "torcao": mm("ângulo entre os eixos fixos em graus; zero é o plano"),
            "s2": mm("mm que a manivela anda sobre o eixo dela, a partir da perpendicular comum"),
            "s4": mm("mm que o balancim anda sobre o eixo dele"),
            "quantidade": { "type": "integer", "description": "combinações sorteadas; padrão 4000" },
            "semente": { "type": "integer", "description": "a mesma semente dá a mesma tabela" },
            "propostas": { "type": "integer", "description": "quantas devolver; padrão 5" },
            "proposta": { "type": "integer", "description": "qual detalhar ou criar; padrão 1. Em criar, repita o pedido e a semente do estudo" },
            "ramo": { "type": "boolean", "description": "qual das duas montagens; ausente, a que transmite melhor" },
            "tolerancia": mm("erro de cada barra na fabricação, em mm para mais ou para menos; padrão 0,1"),
            "posicoes": { "type": "integer", "description": "pontos das curvas; padrão 24" },
        }),
        &[],
    );
    let pecas = json!({
        "relatorio": { "type": "string", "description": "em estudar: grava a página .html com gráficos e o mecanismo mexendo" },
        "sobrescrever": { "type": "boolean" },
        "largura": mm("mm da barra; padrão pelo tamanho"),
        "espessura": mm("mm"),
        "pino": mm("diâmetro em mm"),
        "folga": mm("diferença entre os diâmetros do furo e do pino em mm; padrão 0,2"),
        "material": { "type": "string", "description": "padrão Aço 1020" },
        "em_pe": { "type": "boolean", "description": "padrão true: o plano do mecanismo é o XZ, e o peso age nele" },
        "inicio": { "description": "ângulo da manivela na montagem, em graus; [a, b] com 5 barras. É o zero do giro das juntas", "anyOf": [{ "type": "number" }, { "type": "array", "items": { "type": "number" } }] },
        "nome": { "type": "string" },
        "prefixo": { "type": "string", "description": "começo do nome dos arquivos .fkp" },
    });
    if let (Some(p), Value::Object(x)) = (v["properties"].as_object_mut(), pecas) {
        p.extend(x);
    }
    v
}

fn e_simular_pessoa() -> Value {
    let ponto = |d: &str| json!({ "type": "array", "items": { "type": "number" }, "description": d });
    let n = |d: &str| json!({ "type": "number", "description": d });
    let liga = |d: &str| json!({ "type": "boolean", "description": d });
    let passo = json!({
        "acao": { "enum": ["andar", "virar", "subir", "descer", "porta", "soltar_porta", "apoiar", "alcancar", "agachar", "ajoelhar", "inclinar", "esperar"] },
        "nome": { "type": "string", "description": "como a ação aparece no relatório" },
        "ate": { "description": "andar: ponto do piso [x, y]. porta e soltar_porta: valor final da junta" },
        "giro": n("andar, virar, porta: para que lado a pessoa olha no fim, em graus a partir de +X"),
        "sem_virar": liga("andar de lado ou de costas, sem virar o corpo"),
        "escada": {
            "type": "object",
            "description": "subir e descer; dada uma vez, as próximas ações a lembram",
            "properties": {
                "degraus": { "type": "array", "items": { "type": "array", "items": { "type": "number" } }, "description": "meio de cada piso, de baixo para cima" },
                "chegada": ponto("onde os dois pés param lá em cima"),
                "chao": n("altura do chão embaixo; padrão 0"),
                "profundidade": n("medida do degrau no sentido da subida"),
                "corrimao_esquerdo": { "type": "array", "description": "dois pontos do eixo do tubo, o de baixo e o de cima, à esquerda de quem sobe" },
                "corrimao_direito": { "type": "array", "description": "o mesmo, à direita de quem sobe" },
            },
            "required": ["degraus", "chegada", "profundidade"],
        },
        "de_frente": liga("descer olhando para baixo; padrão false: de costas, olhando os degraus"),
        "junta": { "type": "string", "description": "junta que a pessoa move" },
        "grau": { "enum": ["giro", "curso"] },
        "componente": { "type": "string", "description": "peça da pega; ausente, a que se move com a junta" },
        "pega": ponto("porta: onde a mão segura, no mundo, com as peças onde estão agora"),
        "de": n("valor da junta no começo; ausente, o de agora ou o da ação anterior"),
        "mao": { "enum": ["esquerda", "direita"] },
        "caminho": { "type": "array", "items": { "type": "array", "items": { "type": "number" } }, "description": "porta: pontos do piso por onde a pessoa anda enquanto leva a peça" },
        "trinco": { "type": "object", "description": "junta solta antes de abrir: {junta, valor}" },
        "segurar": liga("porta: continua segurando no fim"),
        "curva": { "type": "array", "items": { "type": "array", "items": { "type": "number" } }, "description": "soltar_porta: [segundos, valor da junta], como simular_mecanismo devolve" },
        "mao_esquerda": ponto("ponto que a mão esquerda segura"),
        "mao_direita": ponto("ponto que a mão direita segura"),
        "tronco": n("apoiar e alcancar: inclinação do tronco em graus"),
        "joelho": { "enum": ["esquerdo", "direito"], "description": "ajoelhar: qual vai ao chão" },
        "graus": n("inclinar: quanto o tronco vai para a frente"),
        "tempo": n("segundos na posição, ou que a porta leva"),
    });
    objeto(
        json!({
            "nome": { "type": "string", "description": "nome do manequim; padrão Operador. Simular de novo com o mesmo nome troca o anterior" },
            "inicio": objeto(json!({ "ponto": ponto("[x, y, z] do piso onde a pessoa começa"), "giro": n("para que lado olha, em graus a partir de +X") }), &["ponto"]),
            "roteiro": { "type": "array", "description": "ações em ordem", "items": objeto(passo, &["acao"]) },
            "corpos": { "type": "array", "description": "o primeiro fica na montagem e na animação; padrão homem P50, mulher P5 e homem P95", "items": objeto(json!({ "sexo": { "enum": ["feminino", "masculino"] }, "percentil": { "enum": [5, 50, 95] } }), &["sexo", "percentil"]) },
            "relatorio": { "type": "string", "description": "grava a página .html com as conclusões e a animação" },
            "sobrescrever": { "type": "boolean" },
        }),
        &["inicio", "roteiro"],
    )
}

fn e_conferir_interferencia() -> Value {
    objeto(
        json!({
            "tolerancia": { "type": "number", "description": "volume comum mínimo em mm³; padrão 0,01" },
            "contato": { "type": "boolean", "description": "lista também as peças só encostadas" },
            "varrer": {
                "type": "object", "description": "confere em várias posições de uma junta",
                "properties": { "junta": { "type": "string" }, "grau": grau(), "de": { "type": "number" }, "ate": { "type": "number" }, "posicoes": { "type": "integer", "minimum": 2, "maximum": 200, "description": "padrão 10" } },
                "required": ["junta", "de", "ate"],
            },
        }),
        &[],
    )
}

fn e_colorir() -> Value {
    objeto(
        json!({
            "cor": { "type": ["array", "string", "null"], "items": { "type": "integer" }, "description": "[r, g, b] de 0 a 255, \"#rrggbb\" ou null" },
            "item": { "type": "string", "description": "id de um item da árvore" }, "componente": { "type": "string", "description": "id de um componente da montagem" },
        }),
        &["cor"],
    )
}

fn e_publicacoes() -> Value {
    objeto(json!({ "arquivo": { "type": "string", "description": "peça .fkp da pasta" } }), &["arquivo"])
}

fn e_vincular() -> Value {
    objeto(
        json!({
            "de": { "type": "string", "description": "peça .fkp que publica" }, "publicacao": { "type": "string", "description": "nome do valor, de ver_publicacoes" },
            "para": { "type": "string", "description": "peça .fkp que recebe; ausente, a montagem em edição" },
            "parametro": { "type": "string", "description": "parâmetro que passa a seguir o valor; se não existe, é criado" },
            "sobrescrever": { "type": "boolean" },
        }),
        &["de", "publicacao"],
    )
}

fn e_atualizar_vinculos() -> Value {
    objeto(json!({ "sobrescrever": { "type": "boolean", "description": "aceite para regravar as peças com vínculo" } }), &["sobrescrever"])
}

fn e_salvar_recurso() -> Value {
    objeto(
        json!({
            "arquivo": { "type": "string", "description": "destino .fku" },
            "nome": { "type": "string" }, "descricao": { "type": "string" },
            "itens": { "type": "array", "items": { "type": "string" }, "minItems": 1, "description": "ids dos comandos e das referências" },
            "entradas": { "type": "array", "items": {
                "type": "object",
                "properties": { "nome": { "type": "string" }, "descricao": { "type": "string" }, "onde": { "type": "array", "items": { "type": "string" }, "minItems": 1, "description": "item.campo, por exemplo esboco2.posicao" } },
                "required": ["nome", "onde"],
            } },
            "publicados": { "type": "array", "items": {}, "description": "nome do parâmetro, ou {nome, descricao, minimo, maximo}" },
            "sobrescrever": { "type": "boolean" },
        }),
        &["arquivo", "itens"],
    )
}

fn e_ver_recursos() -> Value {
    objeto(json!({ "arquivo": { "type": "string", "description": "recurso .fku da pasta" } }), &[])
}

fn entradas_e_valores() -> Value {
    json!({
        "entradas": { "type": "object", "description": "valor de cada entrada: plano \"XY\" ou {referencia}; posicao [u, v] em mm no plano do esboço; arestas e faces em pontos [x, y, z] sobre elas" },
        "valores": { "type": "object", "description": "número ou expressão de cada parâmetro publicado; o que falta usa o padrão" },
    })
}

fn e_inserir_recurso() -> Value {
    objeto(juntar(entradas_e_valores(), json!({ "arquivo": { "type": "string" }, "id": { "type": "string", "description": "nome curto desta inserção; vira prefixo dos itens e parâmetros" } })), &["arquivo"])
}

fn e_atualizar_recurso() -> Value {
    objeto(juntar(entradas_e_valores(), json!({ "id": { "type": "string", "description": "ausente, todos os recursos da peça" } })), &[])
}

fn e_roteiro() -> Value {
    objeto(
        json!({
            "arquivo": { "type": "string", "description": "roteiro .json da pasta" },
            "roteiro": {
                "type": "object", "description": "o roteiro escrito aqui, no lugar de `arquivo`",
                "properties": {
                    "formato": { "const": "fenkra-roteiro" }, "format_version": { "const": 1 }, "nome": { "type": "string" }, "descricao": { "type": "string" },
                    "parametros": { "type": "object", "description": "nome e valor padrão" },
                    "passos": { "type": "array", "items": { "type": "object" }, "description": "{comando, args}, {repetir, indice, passos}, {se: {a, op, b}, entao, senao} ou {definir: {nome: conta}}" },
                },
                "required": ["formato", "format_version", "passos"],
            },
            "valores": { "type": "object", "description": "valores para os parâmetros do roteiro" },
            "simular": { "type": "boolean", "description": "só devolve a lista de comandos" },
        }),
        &[],
    )
}

fn matriz() -> Value {
    json!({ "type": "array", "description": "rotação 3 × 3, linha a linha: as linhas são os eixos X, Y e Z da peça no mundo" })
}

fn e_inserir() -> Value {
    objeto(
        juntar(
            identificacao(),
            json!({
                "arquivo": { "type": "string", "description": "peça .fkp da pasta do projeto (grave com salvar_peca)" },
                "origem": { "type": "array", "items": { "type": "number" }, "description": "posição [x, y, z] da origem da peça; padrão 0" },
                "rotacao": matriz(),
                "fixo": { "type": "boolean", "description": "fixo não se move; padrão: só o primeiro componente" },
            }),
        ),
        &["arquivo"],
    )
}

fn e_restringir() -> Value {
    objeto(
        json!({
            "id": { "type": "string" },
            "tipo": { "enum": ["coincidente", "contato", "tangente", "largura", "distancia", "angulo", "paralela", "perpendicular"], "description": "contato: faces de frente uma para a outra; coincidente: mesmo plano, eixo ou ponto; tangente: face cilíndrica com plano ou com outra cilíndrica; largura: b no meio das faces a e a2" },
            "a": componente_ref("elemento do primeiro componente"), "b": componente_ref("elemento do segundo componente"),
            "a2": componente_ref("largura: a outra face, paralela a `a`, do mesmo componente"), "b2": componente_ref("largura: a outra face do item, se ele também é medido entre duas faces"),
            "valor": valor("distância em mm ou ângulo em graus"),
            "invertida": { "type": "boolean", "description": "coincidente com as normais opostas" },
            "alinhamento": { "enum": ["mesmo", "oposto", "livre"], "description": "sentido das normais em distância, ângulo e paralela" },
            "lado_invertido": { "type": "boolean", "description": "mede a distância do outro lado da normal de a" },
        }),
        &["tipo", "a", "b"],
    )
}

fn e_mover() -> Value {
    objeto(
        json!({
            "componente": { "type": "string" },
            "origem": { "type": "array", "items": { "type": "number" }, "description": "posição absoluta da origem da peça" },
            "rotacao": matriz(),
            "deslocar": { "type": "array", "items": { "type": "number" }, "description": "translação relativa [dx, dy, dz]" },
            "girar": { "type": "object", "description": "{eixo: X, Y, Z ou [x, y, z], angulo em graus, centro?: [x, y, z]}; centro padrão é a origem da peça" },
        }),
        &["componente"],
    )
}

fn e_bom() -> Value {
    objeto(json!({ "nivel": { "enum": ["topo", "pecas", "estruturada"], "description": "padrão topo" } }), &[])
}

fn e_salvar_montagem() -> Value {
    arquivo_e_sobrescrever("caminho .fka (montagem que o aplicativo abre) ou .fkx (formato aberto: componentes e posições, sem restrições) relativo à pasta do projeto")
}

fn e_inserir_biblioteca() -> Value {
    objeto(
        juntar(
            identificacao(),
            json!({
                "familia": { "type": "string", "description": "id da família (consultar_biblioteca), como iso4762" },
                "tamanho": { "type": "string", "description": "designação, como M6" },
                "comprimento": { "type": "number", "description": "mm, para parafuso, rebite, trilho e cilindro; ausente, o da série que a norma sugere" },
                "arquivo": { "type": "string", "description": ".fkp onde a peça fica na pasta; ausente, o nome sai da peça (iso-4762-m6x20.fkp)" },
                "origem": { "type": "array", "items": { "type": "number" }, "description": "posição [x, y, z] do componente; a face de apoio da cabeça fica em z = 0 da peça e a haste vai para -Z" },
                "rotacao": matriz(),
                "fixo": { "type": "boolean" },
            }),
        ),
        &["familia", "tamanho"],
    )
}

fn t_chapa(a: &Value) -> Result<Value, ErroApi> {
    cotas_em_texto(a, &["espessura", "raio", "fator_k", "compensacao", "alivio", "canto"])
}

pub const FERRAMENTAS: [Ferramenta; 76] = [
    Ferramenta { nome: "consultar_step", titulo: "Consultar STEP", descricao: "Lista caixa envolvente, massa, faces, arestas, planos, cilindros e furos de um STEP do projeto. Os planos trazem a normal para fora, as arestas trazem a fórmula, e os furos já vêm agrupados. Exige o aceite --liberar-step.", comando: "topologia", le_step: true, somente_leitura: true, esquema: e_consultar, traduzir: t_consultar },
    edicao("nova_peca", "Nova peça", "Começa uma peça vazia.", "nova_peca", e_nova, igual),
    edicao("abrir_peca", "Abrir peça", "Abre uma peça .fkx ou .fkp do projeto.", "abrir", e_abrir, igual),
    leitura("listar_parametros", "Listar parâmetros", "Parâmetros da peça, com expressão e valor.", "parametros", sem_args, igual),
    edicao("definir_parametro", "Definir parâmetro", "Cria ou muda um parâmetro. Use o nome nas cotas e comandos para a peça continuar editável.", "definir_parametro", e_parametro, igual),
    edicao("criar_plano", "Criar plano", "Plano para esboçar fora da origem: deslocado de outro, girado em torno de um eixo ou sobre uma face plana da peça (aba inclinada).", "criar_plano", e_plano, igual),
    edicao("criar_esboco", "Criar esboço", "Esboço com geometria, restrições e cotas, no formato de esboço do .fkx. Devolve os graus de liberdade restantes.", "criar_esboco", e_esboco, igual),
    edicao("extrudar", "Extrudar", "Extrusão de um esboço: une, corta ou intersecta.", "extrudar", e_extrudar, igual),
    edicao("furar", "Furar", "Furo em cada ponto de um esboço.", "furar", e_furar, t_furo),
    edicao("filetar", "Filetar", "Filete nas arestas indicadas.", "filetar", e_filetar, t_filete),
    edicao("chanfrar", "Chanfrar", "Chanfro nas arestas indicadas.", "chanfrar", e_chanfrar, t_chanfro),
    edicao("desfazer", "Desfazer", "Volta o último comando que mudou a peça.", "desfazer", sem_args, igual),
    leitura("recalcular", "Recalcular", "Recalcula e devolve o status de cada item, volume, área e caixa.", "recalcular", sem_args, igual),
    leitura("medir", "Medir", "Volume, área, centroide, inércia e caixa da peça.", "medir", sem_args, igual),
    leitura("ver", "Ver a peça", "Imagem da peça em edição, sem aplicativo aberto: vista (frente, tras, topo, base, esquerda, direita, iso ou todas, que junta quatro), corte por plano (eixo, posição em mm, lado que fica) e zoom. A imagem volta como imagem; use para conferir o que montou antes de comparar. O corte pinta a face interna de laranja.", "ver", e_ver, t_ver),
    leitura("topologia_modelo", "Topologia da peça", "Faces, arestas, planos, cilindros e furos da peça em edição. Use os meios das arestas para filetar.", "topologia", e_topologia, t_topologia),
    Ferramenta { nome: "comparar_alvo", titulo: "Comparar com o alvo", descricao: "Checador de similaridade: compara a peça com o STEP alvo por volume, área, centroide, caixa, inércia, furos por diâmetro e distância entre superfícies, e diz onde diverge. Exige o aceite --liberar-step.", comando: "comparar", le_step: true, somente_leitura: true, esquema: e_comparar, traduzir: t_comparar },
    edicao("salvar_peca", "Salvar peça", "Grava a peça em .fkx ou .fkp. Nunca troca um arquivo que existe sem `sobrescrever`.", "salvar", e_salvar, igual),
    leitura("selecionar", "Selecionar faces ou arestas", "Seleção semântica: em palavras (`descricao`: \"face superior\", \"aresta mais longa\", \"furos de 8 mm\") ou por campos (lado, tipo, raio, ordem, perto). Devolve `pontos` prontos para `arestas` de filetar e chanfrar ou `faces` de criar_casca.", "selecionar", e_selecionar, igual),
    leitura("reconhecer_features", "Reconhecer features", "O que a geometria da peça em edição mostra: furos passantes e cegos (com rebaixo, escareado e ponta), filetes e chanfros, com medidas e centro. É inferência da forma, não histórico.", "features", e_topologia_sem_secoes, t_topologia),
    leitura("verificar", "Verificar requisitos", "Confere os requisitos da peça, um resultado por requisito com o que foi medido: massa, furos, folga e interferência entre corpos, caixa máxima e se um parâmetro trocado chega na forma. Serve de critério quando não há STEP alvo. Não muda a peça.", "verificar", e_verificar, igual),
    leitura("consultar_biblioteca", "Consultar biblioteca de normas", "Famílias de fixadores normalizados, tamanhos, medidas e a faixa do furo de passagem. Use antes de furar para um parafuso.", "biblioteca", e_biblioteca, igual),
    edicao("exportar_step", "Exportar STEP", "Grava o sólido em STEP. Nunca troca um arquivo que existe sem `sobrescrever`.", "exportar", e_exportar, t_exportar_step),
    edicao("exportar", "Exportar", "Grava a peça ou a montagem no formato da extensão: step, iges, brep, 3dm, stl, 3mf, obj, ply, amf, off, 3ds, glb, usdz, ifc, nc1 (perfis) ou dxf (chapa planificada). Formato que não se aplica à peça devolve erro. Desenho 2D sai por detalhar.", "exportar", e_exportar_arquivo, igual),
    edicao("pacote_fabrica", "Pacote de fábrica", "Grava num ZIP ou pasta o que a oficina precisa: PDF, STEP, DXF planificado de cada chapa, NC1 dos perfis, lista de peças e de corte, com nomes por regra. Vem do projeto da pasta, da montagem em edição ou da peça aberta. Se faltar um dado, responde `gerado: false` com as pendências; mostre-as à pessoa antes de repetir com gerar_com_faltas.", "pacote_fabrica", e_pacote_fabrica, igual),
    edicao("custos", "Custos", "Custo, margem e preço da peça aberta ou da montagem, com a conta aberta. Sem `modelo` os preços são de exemplo (diga isso à pessoa). O que falta fica pendente, com o total vazio.", "custos", e_custos, igual),
    edicao("escada_guarda_corpo", "Escada e guarda-corpo (NR-12)", "Gera escada com degraus, longarinas e guarda-corpo, ou guarda-corpo ao longo da borda de uma plataforma, e devolve os itens do Anexo III da NR-12 que passam ou não. Refaz-se quando um parâmetro citado muda.", "escada_guarda", e_escada, igual),
    edicao("editar_membros", "Editar vários membros", "Muda perfil, orientação (ângulo, espelho, ancoragem) e encaixe (canto, folga, corte, parede, face, rasgo, ordem de montagem) de vários membros estruturais de uma vez. O que não for dado fica como está.", "editar_membros", e_editar_membros, igual),
    edicao("soldar_juntas", "Soldar juntas", "Um cordão de filete em cada ponta de membro que encosta em outro (ou no pé sobre a chapa), sem precisar dar pontos. Junta que já tem cordão é pulada e contada. A perna aceita parâmetro; o programa não a dimensiona (sem pedido, 5 mm, a definir pelo responsável). Refaz-se quando um parâmetro muda.", "soldar_juntas", e_juntas, igual),
    leitura("analisar_estrutura", "Analisar estrutura", "Análise linear de barras com peso próprio, carga do piso e, se pedidas, cargas de guarda-corpo, degraus e horizontal na plataforma, em várias combinações: esforços, flecha, verificação do aço por barra com a combinação que manda, reações e o perfil do catálogo que resolveria. Pré-dimensionamento: quem aprova é o engenheiro.", "analisar_estrutura", e_analise, igual),
    leitura("interferencias", "Interferências da estrutura", "Sólidos estruturais que ocupam o mesmo espaço, par a par, com o volume em comum e o lugar.", "interferencias", e_interferencias, igual),
    leitura("lista_de_solda", "Lista de solda", "Cordões com perna, padrão, número de caminhos, comprimento total e comprimento de fato soldado.", "lista_de_solda", sem_args, igual),
    leitura("verificar_soldas", "Verificar soldas", "Aproveitamento de cada cordão de filete com os esforços do pórtico: verificada, reprovada ou não verificada com o motivo, mais perna necessária, pior ponto, a conta e o texto para o memorial. Nada fica gravado na peça. Pré-dimensionamento: quem aprova é o engenheiro.", "verificar_soldas", e_verificar_soldas, igual),
    leitura("verificar_rebites", "Verificar rebites", "Junta rebitada em cisalhamento com a carga dada: corte do rebite, esmagamento, rasgamento na borda e seção líquida, ou não verificada com o motivo. Pré-dimensionamento: quem aprova é o engenheiro.", "verificar_rebites", e_rebites, igual),
    edicao("detalhar", "Detalhar", "Faz o desenho 2D inteiro de uma vez: folha e legenda, vistas em 1º diedro e isométrica, cotas, balões, símbolos de solda, tabelas (peças, corte, solda, dobras) e grava em `saida`. Devolve a escala, as cotas, as tabelas e a conferência de sobreposição.", "detalhar", e_detalhar, igual),
    edicao("criar_desenho", "Criar desenho", "Folha vazia para montar em passos: depois adicionar_vista, cotar, anotar_solda, balonar, adicionar_tabela e exportar_desenho.", "criar_desenho", e_criar_desenho, igual),
    edicao("adicionar_vista", "Adicionar vista", "Acrescenta uma vista à folha; a escala e a posição se ajustam.", "adicionar_vista", e_vista, igual),
    edicao("cotar", "Cotar", "Cotas gerais e de furos nas vistas. Com `entre`, cota entre pontos escolhidos por objeto (centro de furo ou chumbador, eixo ou ponta de perfil, canto de placa, ponto de esboço), que acompanha o modelo; `listar` mostra os identificadores.", "cotar", e_cotar, igual),
    edicao("anotar_solda", "Anotar solda", "Um símbolo de solda por cordão.", "anotar_solda", sem_args, igual),
    edicao("balonar", "Balonar", "Balões com o número de item da lista de corte ou de materiais.", "balonar", sem_args, igual),
    edicao("adicionar_tabela", "Adicionar tabela", "Tabela de materiais, corte, solda, dobras ou furos na folha.", "adicionar_tabela", e_tabela, igual),
    leitura("estado_desenho", "Estado do desenho", "Escala, cotas, tabelas, avisos e conferência da folha em edição.", "desenho", sem_args, igual),
    edicao("exportar_desenho", "Exportar desenho", "Grava a folha em pdf, svg, dxf ou dwg.", "exportar_desenho", e_exportar_desenho, igual),
    edicao("salvar_desenho", "Salvar desenho", "Grava o desenho editável .fkd.", "salvar_desenho", e_salvar_desenho, igual),
    leitura("ajuda", "Ajuda", "Campos, exemplo e próximo passo de cada comando.", "ajuda", e_ajuda, igual),
    edicao("definir_chapa", "Definir chapa", "Liga a chapa metálica na peça ou muda espessura, raio de dobra, fator K e compensação. Só os campos informados mudam; a primeira vez parte de 2 mm, raio 2 e K 0,44. Com `planificada` verdadeiro a peça é medida e mostrada desdobrada. Depois use criar_parede_chapa, criar_aba, criar_bainha e dobrar_chapa.", "definir_chapa", e_chapa, t_chapa),
    edicao("nova_montagem", "Nova montagem", "Começa uma montagem vazia, ao lado da peça em edição. Peças entram por inserir_componente a partir de arquivos .fkp da pasta.", "nova_montagem", e_nova, igual),
    edicao("inserir_componente", "Inserir componente", "Põe uma peça .fkp da pasta na montagem, na posição dada. A primeira entra fixa. Devolve o id do componente.", "inserir_componente", e_inserir, igual),
    edicao("restringir", "Restringir componentes", "Restrição entre dois componentes: coincidente, contato, tangente, largura, distância, ângulo, paralela ou perpendicular. A largura põe `b` no meio das faces `a` e `a2`. Cada elemento é uma face (ponto sobre ela no mundo), um plano ou eixo da origem da peça, ou um ponto. Resolve na hora e devolve os graus de liberdade que sobram e o que falhou.", "restringir", e_restringir, igual),
    edicao("mover_componente", "Mover componente", "Muda a posição de um componente (absoluta, deslocamento ou giro) e resolve as restrições de novo: o que está preso volta ao lugar.", "mover_componente", e_mover, igual),
    leitura("ver_montagem", "Estado da montagem", "Componentes com posição, graus de liberdade, volume e caixa de cada um; restrições com o que falhou; volume e caixa do conjunto.", "montagem", sem_args, igual),
    leitura("lista_de_pecas", "Lista de peças", "Lista de peças (BOM) da montagem: item, nome, quantidade, arquivo, PN e volume unitário, no nível topo, pecas (todos os níveis somados) ou estruturada.", "bom", e_bom, igual),
    leitura("lista_de_corte", "Lista de corte", "Estrutural: lista de corte dos membros da peça, um item por perfil, comprimento e corte de ponta iguais, com quantidade, barras de matéria-prima, material, ângulo de cada ponta (0 reto, 45 meia-esquadria) e o comprimento total.", "lista_de_corte", sem_args, igual),
    edicao("inserir_da_biblioteca", "Inserir peça da biblioteca", "Gera uma peça normalizada da biblioteca (parafuso, porca, arruela, rolamento, rebite, guia) pela família e tamanho, grava o .fkp na pasta e, com montagem em edição, insere como componente na posição dada. Sem montagem, só grava. Arquivo igual que já existe é reusado.", "inserir_da_biblioteca", e_inserir_biblioteca, igual),
    edicao("salvar_montagem", "Salvar montagem", "Grava a montagem em .fka, que o aplicativo abre com as restrições, ou em .fkx. Nunca troca um arquivo que existe sem `sobrescrever`.", "salvar_montagem", e_salvar_montagem, igual),
    edicao("abrir_montagem", "Abrir montagem", "Reabre uma montagem .fka da raiz da pasta, com restrições, juntas e acoplamentos. Devolve o estado e os ids para usar nas outras ferramentas.", "abrir_montagem", e_abrir_montagem, igual),
    edicao("criar_junta", "Criar junta", "Junta com movimento entre dois componentes, medida a partir da posição de agora: revolucao (gira no eixo), prismatica (desliza na direção de `a`), cilindrica, parafuso (`passo` em mm por volta), esferica, planar ou rigida. Revolução, cilíndrica e parafuso alinham os dois eixos; prismática e rígida prendem as peças como estão, e `b` só diz o componente. `limites` já pode vir junto.", "criar_junta", e_criar_junta, igual),
    edicao("limitar_junta", "Limitar junta", "Muda a faixa de movimento de cada grau da junta, em graus ou mm a partir da posição em que ela foi criada. null abre um extremo ou, no lugar da faixa, tira o limite.", "limitar_junta", e_limitar_junta, igual),
    edicao("mover_junta", "Mover junta", "Leva a junta ao valor pedido e as peças presas a ela vão junto. O limite segura: compare `pedido` com `alcancado`.", "mover_junta", e_mover_junta, igual),
    edicao("acoplar_juntas", "Acoplar juntas", "Liga o movimento de duas juntas: engrenagem (razão −z1/z2 entre dois giros), pinhao_cremalheira (mm por volta, giro em `a` e curso em `b`) ou cabo (curso de `b` por curso de `a`).", "acoplar_juntas", e_acoplar, igual),
    leitura("conferir_interferencia", "Conferir interferência", "Volume comum entre as peças da montagem, na posição de agora ou, com `varrer`, ao longo do movimento de uma junta (diz em que valor começa). Não muda a montagem. Para sólidos dentro de uma peça estrutural, use interferencias.", "conferir_interferencia", e_conferir_interferencia, igual),
    leitura("simular_mecanismo", "Simular mecanismo", "Movimento da montagem com peso, forças, atrito, limites e contato entre peças: posição, velocidade, reação de cada junta e torque dos motores. Com `segurar`, o equilíbrio parado. Peças rígidas, sem folga. Não muda a montagem.", "simular_mecanismo", e_simular_mecanismo, igual),
    leitura("tensao_no_mecanismo", "Tensão no mecanismo", "Simula o mecanismo e calcula a tensão numa peça móvel: leva ao cálculo por elementos finitos as reações das juntas, os contatos, o peso e a inércia do pior instante, e a força de cada batida pela energia do choque. Devolve tensão, deslocamento, fator de segurança e a diferença entre a reação do cálculo e a do mecanismo. Pré-dimensionamento.", "tensao_no_mecanismo", e_tensao_no_mecanismo, igual),
    edicao("criar_prendedores", "Criar prendedores", "Põe parafusos ou rebites da biblioteca nos furos da montagem, com arruelas e porca, no comprimento da norma, presos às peças. Com o `id` de um conjunto que já existe, troca o parafuso, o tamanho ou a classe dele.", "criar_prendedores", e_criar_prendedores, igual),
    leitura("verificar_prendedores", "Verificar prendedores", "Diz se os parafusos ou rebites da montagem aguentam. A força em cada um sai do equilíbrio das peças: peso, pior instante do movimento, pancadas e cargas dadas. Diâmetro, classe, espessura, furo, borda e material são lidos do modelo. Verifica tração, corte, os dois juntos, esmagamento, rasgo até a borda e escorregamento, com a conta de cada um, e sugere o menor tamanho que passa. Falta de dado sai como não verificada, com o motivo. Pré-dimensionamento: quem aprova é o engenheiro.", "verificar_prendedores", e_verificar_prendedores, igual),
    edicao("quatro_barras", "Quatro barras", "Mecanismo de 4 barras (plano ou com eixos cruzados) ou de 5 barras com 2 motores. `estudar` só lê: sorteia proporções, dá a estatística, propõe medidas para o curso e o tempo pedidos e traz as curvas da volta (saída, velocidade, transmissão, vantagem mecânica) e o efeito da tolerância; com `relatorio`, grava uma página HTML. Aceita também `medidas` prontas ou três `pares` de ângulos. `criar` grava as peças .fkp editáveis, com olhais, furos e pinos, e põe a montagem com as juntas em edição, pronta para simular_mecanismo.", "quatro_barras", e_quatro_barras, igual),
    edicao("simular_pessoa", "Simular pessoa", "Uma pessoa usando o projeto da montagem em edição: anda, sobe e desce a escada pelo corrimão, abre a porta e a solta, apoia as mãos, agacha, ajoelha e inclina o tronco, com o pé preso onde pisou e a mão presa onde segura. Repete em corpos de tamanhos diferentes e confere choque com as peças, folga, altura livre, alcance, equilíbrio e postura (RULA e REBA). Guarda o manequim com a animação na montagem e, com `relatorio`, grava a página HTML com conclusões e medidas. Triagem, não laudo.", "simular_pessoa", e_simular_pessoa, igual),
    edicao("colorir", "Colorir", "Cor da peça inteira, de um item da árvore (`item`) ou de um componente da montagem (`componente`). null tira a cor própria.", "colorir", e_colorir, igual),
    leitura("ver_publicacoes", "Ver publicações", "O que uma peça .fkp da pasta oferece às outras: valores e geometria publicados.", "publicacoes", e_publicacoes, igual),
    edicao("vincular", "Vincular valor entre peças", "Faz um parâmetro seguir o valor publicado por outra peça .fkp. Com `para`, grava o vínculo nessa peça (pede `sobrescrever`); sem `para`, cria um parâmetro na montagem em edição, para usar em restringir. Publique antes com definir_parametro e salve.", "vincular", e_vincular, igual),
    edicao("atualizar_vinculos", "Atualizar vínculos", "Depois de mudar e salvar a peça de origem, leva os valores publicados às outras peças e à montagem e resolve de novo. Regrava os .fkp que têm vínculo, por isso pede `sobrescrever`.", "atualizar_vinculos", e_atualizar_vinculos, igual),
    edicao("salvar_recurso", "Salvar recurso de usuário", "Guarda comandos da peça num arquivo .fku para usar em outras peças. `entradas` são os campos que mudam em cada uso (plano, base, eixo, direcao, esboco, caminho, arestas, aresta, faces e posicao de esboço); `publicados` são os parâmetros que quem insere pode mudar. O que os itens usam de fora precisa estar em `itens` ou ser entrada.", "salvar_recurso", e_salvar_recurso, igual),
    leitura("ver_recursos", "Ver recursos de usuário", "Com `arquivo`, as entradas e os parâmetros que um .fku pede. Sem ele, os recursos já postos na peça e quais estão desatualizados.", "recursos", e_ver_recursos, igual),
    edicao("inserir_recurso", "Inserir recurso de usuário", "Põe um .fku na peça em edição. Pode ser inserido várias vezes, com entradas e valores diferentes. Veja antes com ver_recursos o que ele pede.", "inserir_recurso", e_inserir_recurso, igual),
    edicao("atualizar_recurso", "Atualizar recurso de usuário", "Refaz na peça os recursos cuja definição mudou, guardando entradas e valores; ou troca entradas e valores de um deles (`id`).", "atualizar_recurso", e_atualizar_recurso, igual),
    edicao("roteiro", "Roteiro", "Sequência de comandos do Fenkra em JSON, com parâmetros, `repetir`, `se`, `definir` e contas em ${...}. Serve para padrões e famílias de peças que pediriam dezenas de chamadas. Não roda código. É tudo ou nada: se um passo falha, a sessão volta ao que era. Use `simular` para ver os comandos antes. Os nomes em `comando` são os da linha de comando (ajuda), não os das ferramentas.", "roteiro", e_roteiro, igual),
];
