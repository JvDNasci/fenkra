// SPDX-License-Identifier: LGPL-2.1-or-later
//! Ferramentas geradas do esquema publicado da árvore (B420). Cada `tipo` de comando do esquema que não
//! tem ferramenta escrita à mão vira uma, com o esquema de entrada tirado do próprio arquivo. Comando
//! novo no formato chega ao agente sem código aqui: só o título e a descrição ficam numa tabela, e o que
//! não estiver nela sai com texto genérico.
//!
//! A lista continua fechada: o que o esquema não descreve não vira ferramenta, e toda chamada passa
//! pelo comando `adicionar` da sessão, que valida no mesmo esquema antes de montar.

use fenkra_cli::ErroApi;
use serde_json::{json, Map, Value};
use std::sync::OnceLock;

/// `tipo` que já têm ferramenta escrita à mão, com descrição e conversões próprias.
const A_MAO: [&str; 5] = ["esboco", "extrusao", "furo", "filete", "chanfro"];

/// (tipo, nome da ferramenta, título, descrição). Tipo fora desta tabela ganha `adicionar_<tipo>`.
const TEXTOS: [(&str, &str, &str, &str); 20] = [
    ("ligacao", "criar_ligacao", "Ligação estrutural", "Estrutural: ligação pronta presa à ponta de um membro, com chapas, furos, parafusos ou chumbadores e solda. `ligacao` é placa_de_base, emenda, placa_de_topo, cantoneira ou dobradica; `membro` é o id do item membro, `trecho` o trecho dele e `fim` a ponta final da linha; `outro`, `trecho_outro` e `fim_outro` dão o segundo membro (todas menos placa_de_base). `soldado` troca parafuso por solda. `opcoes` aceita parafuso, espessura, largura, altura, linhas, colunas, borda, passo, perna, embutimento, nervuras, posicao, modelo, n, v e m; o que faltar é sugerido pelo perfil. Pré-dimensionamento, não substitui o projeto."),
    ("solda", "soldar", "Cordão de solda", "Estrutural: cordão de filete onde dois conjuntos de faces se encontram. `faces1` e `faces2` são um ponto sobre cada face (use selecionar); `perna` em mm; `formato` plano, convexo ou concavo. Intermitente: `comprimento` de cada trecho e `passo` (ou `vao`), `alternado` entre os lados. As faces se tocam ou têm folga até `folga_max` (mm, padrão 1); a folga sai na lista de solda."),
    ("parede_chapa", "criar_parede_chapa", "Parede de chapa", "Chapa metálica: parede base com a espessura da peça a partir de um esboço fechado. Ligue a chapa antes com definir_chapa. `inverter` cresce para o outro lado do plano; `meio` divide a espessura pelos dois lados."),
    ("aba", "criar_aba", "Aba de chapa", "Chapa metálica: dobra e parede reta numa aresta reta da chapa. `aresta` é um ponto sobre a aresta (o meio dela; use selecionar). `angulo` em graus, `comprimento` da parte reta; `raio` ausente usa o da chapa. `recuo1` e `recuo2` encurtam as pontas, e `alivio` corta o alívio nelas."),
    ("bainha", "criar_bainha", "Bainha", "Chapa metálica: dobra de 180° na borda. `aresta` é um ponto sobre a aresta; `folga` 0 esmaga, maior que 0 deixa aberta; `forma` fechada, gota ou enrolada."),
    ("dobra", "dobrar_chapa", "Dobra por linha", "Chapa metálica: dobra a chapa plana ao longo da linha de a até b, pontos sobre a face. `angulo` em graus; `inverter` troca o lado que gira; `posicao` diz o que a linha marca na zona dobrada."),
    ("canto_fechado", "fechar_canto", "Fechar canto", "Chapa metálica: fecha o canto entre duas abas de 90° que saem do mesmo vértice. `em` é o vértice da chapa; `encontro` topo (diagonal), sobreposto, sob ou aberto (só o alívio); `folga` em mm entre as faces; `cobertura` de 0 a 1 é quanto da espessura a aba de cima cobre. `alivio` corta o vértice antes, com `alivio_tamanho`. `todos` repete nos outros cantos."),
    ("alivio_canto", "aliviar_canto", "Alívio de canto", "Chapa metálica: corta o vértice no pé de duas abas, na chapa plana e pelo arco das dobras. `em` é o vértice; `tamanho` é o diâmetro ou o lado; `forma` redondo, quadrado, gota, aeronautico ou rasgo."),
    ("recorte_chapa", "recortar_chapa", "Recorte de chapa", "Chapa metálica: recorta por um esboço fechado e acompanha as dobras: o contorno atravessa o raio. `na_planificada` diz que o esboço foi feito sobre a chapa planificada; `reto` corta reto do plano do esboço, sem seguir a dobra."),
    ("dobra_conica", "criar_dobra_conica", "Dobra cônica", "Chapa metálica: tronco de cone de eixo Z com a espessura da chapa (ligue a chapa antes com definir_chapa). `r1` e `r2` são os raios internos da boca menor e da maior (r2 maior que r1), `altura` ao longo do eixo, `centro` o centro da boca menor. `k` ausente usa o fator K da chapa. Planificada, vira o setor de coroa do desenvolvimento exato; em K diferente de 0,5 o volume plano difere um pouco do dobrado, e o comando avisa."),
    ("membro", "criar_membro", "Membro estrutural", "Estrutural: um perfil ao longo de cada linha guia de `caminhos` (curva de esboço {esboco, curva}, linha de referência {referencia}, eixo X/Y/Z ou {pontos}). `secao` e `cotas` dão o perfil: tubo_quadrado [lado, parede], tubo_retangular [largura, altura, parede], tubo_redondo [diâmetro, parede], barra_chata [largura, espessura], barra_redonda [diâmetro], barra_quadrada [lado], perfil_i, perfil_u e perfil_t [altura, aba, alma, mesa], cantoneira [aba a, aba b, espessura], perfil_ue e perfil_ze (dobrados a frio, NBR 6355) [altura, aba, enrijecedor, espessura, raio interno opcional], perfil_ranhurado (alumínio com ranhura T) [lado, abertura, lábio, largura interna, profundidade, furo central]. `canto` trata os encontros (meia_esquadria, aparar, encaixe ou nenhum)."),
    ("placa_extremidade", "criar_placa_extremidade", "Placa de extremidade", "Estrutural: placa na ponta de um membro. `em` é um ponto na face da ponta; `sobra` passa da seção em cada lado (mm, ou paredes com sobra_em = parede); `furos` faz quatro furos nos cantos."),
    ("reforco", "criar_reforco", "Reforço entre membros", "Estrutural: cantoneira de reforço no encontro de dois membros. `em` é um ponto perto do encontro; `aba` e `aba2` são as pernas, `chanfro` corta o canto (0 = triangular); `repeticao` repete ao longo da aresta de encontro."),
    ("revolucao", "revolucionar", "Revolucionar", "Gira um esboço em torno de um eixo: une, corta ou intersecta. `angulo` em graus (360 fecha a volta); `eixo` é X, Y, Z, uma curva do esboço ({esboco, curva}) ou {origem, direcao}. `fina` faz parede fina."),
    ("casca", "criar_casca", "Casca", "Esvazia o sólido deixando parede de `espessura`. `faces` é um ponto sobre cada face que fica aberta: use selecionar com alvo faces para achar esses pontos."),
    ("primitiva", "criar_primitiva", "Primitiva", "Caixa, cilindro, esfera, cone, toro, cunha ou prisma num plano, sem esboço. a, b, c e d são as medidas da forma (caixa: comprimento, largura, altura; cilindro: raio, altura)."),
    ("padrao", "criar_padrao", "Padrão", "Repete itens da árvore: linear (direção, quantidade, espaçamento, e opcionalmente uma segunda direção) ou circular (eixo, quantidade, ângulo). `fontes` são os ids a repetir; sem `fontes`, repete o corpo. `pular` tira cópias pelo índice [i, j]."),
    ("transicao", "criar_transicao", "Transição entre seções", "Sólido que passa por dois ou mais esboços fechados, na ordem de `secoes`: une, corta ou intersecta. Faça cada esboço num plano de criar_plano. `regrada` liga as seções com faces retas; `fechada` volta da última à primeira; `inicio` e `fim` com `condicao` normal saem perpendiculares à seção, com `intensidade` de 0 a 3; `torcao` avança o ponto de partida de cada seção, em vértices, quando o sólido torce."),
    ("varredura", "varrer", "Varredura", "Leva um esboço fechado ao longo de `caminho`: uma curva de outro esboço ({esboco, curva}), uma referência ou {pontos}. O perfil fica num plano normal ao começo da curva. `modo`: corrigido (sem torcer), fixo (mantém a orientação) ou frenet; `fina` faz tubo com essa parede."),
    ("espelho", "espelhar", "Espelhar", "Espelha itens da árvore (ou o corpo inteiro, sem `fontes`) por um plano XY, XZ, YZ ou de referência."),
];

/// Uma ferramenta gerada: nome, textos, esquema de entrada para o agente e o original do arquivo.
pub struct Gerada {
    pub nome: String,
    pub tipo: String,
    titulo: String,
    descricao: String,
    entrada: Value,
    /// o ramo do esquema, com as referências resolvidas, para converter os números
    original: Value,
}

fn esquema() -> &'static Value {
    static E: OnceLock<Value> = OnceLock::new();
    E.get_or_init(|| serde_json::from_str(fenkra_cli::ESQUEMA_ARVORE).expect("o esquema publicado é JSON"))
}

/// Troca cada `$ref` local pelo que ele aponta. O esquema da árvore não tem ciclo; `fundo` corta por
/// garantia.
fn resolver(v: &Value, defs: &Value, fundo: u32) -> Value {
    if fundo > 32 {
        return v.clone();
    }
    match v {
        Value::Object(o) => {
            if let Some(r) = o.get("$ref").and_then(Value::as_str) {
                let nome = r.trim_start_matches("#/$defs/");
                let mut alvo = resolver(&defs[nome], defs, fundo + 1);
                if nome == "expressao" {
                    // a marca fica para a conversão saber que número vira texto
                    alvo["x-expressao"] = json!(true);
                }
                return alvo;
            }
            Value::Object(o.iter().map(|(k, x)| (k.clone(), resolver(x, defs, fundo + 1))).collect())
        }
        Value::Array(l) => Value::Array(l.iter().map(|x| resolver(x, defs, fundo + 1)).collect()),
        _ => v.clone(),
    }
}

/// O que o agente vê: expressões aceitam número, sem a marca interna, e sem `tipo` (vem do nome).
fn para_o_agente(v: &Value) -> Value {
    match v {
        Value::Object(o) => {
            if o.contains_key("x-expressao") {
                return json!({ "type": ["string", "number"], "description": "número (mm ou graus) ou expressão com parâmetros" });
            }
            Value::Object(o.iter().map(|(k, x)| (k.clone(), para_o_agente(x))).collect())
        }
        Value::Array(l) => Value::Array(l.iter().map(para_o_agente).collect()),
        _ => v.clone(),
    }
}

fn entrada_de(ramo: &Value) -> Value {
    let mut e = para_o_agente(ramo);
    if let Some(p) = e["properties"].as_object_mut() {
        p.remove("tipo");
        p.insert("id".into(), json!({ "type": "string", "description": "id do item; ausente, o servidor cria" }));
        p.insert("nome".into(), json!({ "type": "string" }));
    }
    if let Some(r) = e["required"].as_array_mut() {
        r.retain(|x| x != "tipo");
    }
    e
}

/// Todas as ferramentas que o esquema dá, na ordem dele.
pub fn geradas() -> &'static [Gerada] {
    static G: OnceLock<Vec<Gerada>> = OnceLock::new();
    G.get_or_init(|| {
        let e = esquema();
        let defs = &e["$defs"];
        let ramos = defs["comando"]["oneOf"].as_array().cloned().unwrap_or_default();
        ramos
            .iter()
            .map(|r| resolver(r, defs, 0))
            .filter_map(|ramo| {
                let tipo = ramo["properties"]["tipo"]["const"].as_str()?.to_string();
                if A_MAO.contains(&tipo.as_str()) {
                    return None;
                }
                let (nome, titulo, descricao) = TEXTOS
                    .iter()
                    .find(|t| t.0 == tipo)
                    .map(|t| (t.1.to_string(), t.2.to_string(), t.3.to_string()))
                    .unwrap_or_else(|| (format!("adicionar_{tipo}"), tipo.clone(), format!("Acrescenta um item '{tipo}' à árvore, nos campos do formato aberto.")));
                Some(Gerada { nome, tipo, titulo, descricao, entrada: entrada_de(&ramo), original: ramo })
            })
            .collect()
    })
}

impl Gerada {
    pub fn json(&self) -> Value {
        json!({
            "name": self.nome, "title": self.titulo, "description": self.descricao, "inputSchema": self.entrada,
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "openWorldHint": false },
        })
    }

    /// Argumentos do agente para o comando `adicionar`: números onde o arquivo pede texto viram texto,
    /// e o `tipo` vem do nome da ferramenta.
    pub fn traduzir(&self, args: &Value) -> Result<Value, ErroApi> {
        if !args.is_object() {
            return Err(ErroApi::argumento("os argumentos são um objeto"));
        }
        let mut v = converter(args, &self.original);
        if v.get("tipo").is_some_and(|t| t != self.tipo.as_str()) {
            return Err(ErroApi::argumento(format!("esta ferramenta só cria '{}'", self.tipo)));
        }
        v["tipo"] = json!(self.tipo);
        Ok(v)
    }
}

fn pede_texto(s: &Value) -> bool {
    s.get("x-expressao").is_some() || s["type"] == "string"
}

/// Ramo de `oneOf` que serve ao valor: o de mesmo `tipo`, ou o primeiro cujos campos exigidos estão
/// todos presentes.
fn ramo_para<'a>(valor: &Value, ramos: &'a [Value]) -> Option<&'a Value> {
    let o = valor.as_object()?;
    if let Some(t) = o.get("tipo") {
        if let Some(r) = ramos.iter().find(|r| &r["properties"]["tipo"]["const"] == t) {
            return Some(r);
        }
    }
    ramos.iter().find(|r| r["type"] == "object" && r["required"].as_array().is_some_and(|l| l.iter().all(|k| k.as_str().is_some_and(|k| o.contains_key(k)))))
}

/// Anda no valor junto com o esquema e troca número por texto onde o arquivo pede texto.
fn converter(valor: &Value, s: &Value) -> Value {
    if let Some(ramos) = s["oneOf"].as_array() {
        return match ramo_para(valor, ramos) {
            Some(r) => converter(valor, r),
            None if valor.is_number() && ramos.iter().any(pede_texto) => json!(valor.to_string()),
            None => valor.clone(),
        };
    }
    match valor {
        Value::Number(n) if pede_texto(s) => json!(n.to_string()),
        Value::Object(o) => {
            let mut saida = Map::new();
            for (k, x) in o {
                let sub = &s["properties"][k];
                saida.insert(k.clone(), if sub.is_null() { x.clone() } else { converter(x, sub) });
            }
            Value::Object(saida)
        }
        Value::Array(l) => Value::Array(l.iter().map(|x| converter(x, &s["items"])).collect()),
        _ => valor.clone(),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn revolucao_padrao_espelho_casca_e_primitiva_saem_do_esquema() {
        let nomes: Vec<&str> = geradas().iter().map(|g| g.nome.as_str()).collect();
        for n in ["revolucionar", "criar_padrao", "espelhar", "criar_casca", "criar_primitiva"] {
            assert!(nomes.contains(&n), "{nomes:?}");
        }
        // as escritas à mão não se repetem
        assert!(!nomes.iter().any(|n| n.contains("extrusao") || n.contains("filete")), "{nomes:?}");
        for g in geradas() {
            let e = &g.entrada;
            assert_eq!(e["type"], "object");
            assert!(e["properties"]["tipo"].is_null(), "{}", g.nome);
            assert!(!e.to_string().contains("$ref"), "{}: referência sem resolver", g.nome);
            assert!(!e.to_string().contains("x-expressao"), "{}: marca interna vazou", g.nome);
        }
    }

    #[test]
    fn numero_vira_texto_onde_o_arquivo_pede_expressao() {
        let g = geradas().iter().find(|g| g.tipo == "padrao").unwrap();
        let v = g
            .traduzir(&json!({ "forma": { "tipo": "circular", "eixo": "Z", "quantidade": 6, "angulo": 360 }, "fontes": ["furo1"] }))
            .unwrap();
        assert_eq!(v["tipo"], "padrao");
        assert_eq!(v["forma"]["quantidade"], "6", "{v}");
        assert_eq!(v["forma"]["angulo"], "360", "{v}");
        // eixo continua enum, e a lista de ids não muda
        assert_eq!(v["forma"]["eixo"], "Z");
        assert_eq!(v["fontes"], json!(["furo1"]));
        let r = geradas().iter().find(|g| g.tipo == "revolucao").unwrap();
        let v = r.traduzir(&json!({ "esboco": "e1", "eixo": { "origem": [0, 0, 0], "direcao": [0, 0, 1] }, "angulo": 90, "operacao": "unir" })).unwrap();
        assert_eq!(v["angulo"], "90");
        // coordenadas são números de verdade: não viram texto
        assert_eq!(v["eixo"]["origem"], json!([0, 0, 0]), "{v}");
    }

    #[test]
    fn tipo_trocado_e_recusado() {
        let g = geradas().iter().find(|g| g.tipo == "espelho").unwrap();
        assert!(g.traduzir(&json!({ "tipo": "casca", "plano": "XY" })).is_err());
    }
}
