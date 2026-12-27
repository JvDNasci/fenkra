// SPDX-License-Identifier: LGPL-2.1-or-later
//! Mecanismo de barras pela sessão (B674): estatística para escolher as medidas e geração das peças com
//! a montagem. As contas são de `fenkra_montagem::barras4`, e as peças de `barras4_pecas`.

use super::Montagem;
use crate::ErroApi;
use fenkra_core::materiais;
use fenkra_montagem::barras4::{self, Cinco, Classe, Estatistica, Medida, Pedido, Posicao, Quatro, Volta};
use fenkra_montagem::barras4_pecas::{self, Feito, Medidas, Receita};
use serde_json::{json, Value};
use std::f64::consts::TAU;

mod relatorio;

pub(crate) const CAMPOS: &[&str] = &[
    "acao", "barras", "medidas", "pares", "curso", "razao_tempo", "transmissao_minima", "faixa", "base", "torcao", "s2", "s4", "quantidade", "semente", "propostas", "proposta", "ramo", "tolerancia", "posicoes",
    "relatorio", "sobrescrever", "largura", "espessura", "pino", "folga", "material", "em_pe", "inicio", "nome", "prefixo",
];

const NOMES_4: [&str; 4] = ["manivela", "acoplador", "balancim", "base"];
const NOMES_5: [&str; 5] = ["manivela_1", "barra_1", "barra_2", "manivela_2", "base"];

/// Um mecanismo de quatro barras escolhido: medidas em mm e ângulo em rad.
#[derive(Clone, Copy)]
pub(super) struct Escolha {
    pub l: [f64; 4],
    pub ramo: bool,
    pub torcao: f64,
    pub s2: f64,
    pub s4: f64,
}

impl Escolha {
    pub fn quatro(&self) -> Quatro {
        Quatro::espacial(self.l, self.torcao, self.s2, self.s4)
    }
    pub fn plano(&self) -> bool {
        self.torcao == 0. && self.s2 == self.s4
    }
}

/// Tudo o que o relatório mostra.
pub(super) struct Estudo {
    pub estatistica: Option<(Pedido, Estatistica, f64)>,
    pub escolha: Escolha,
    pub volta: Volta,
    pub tolerancia: f64,
    pub curso_fabricado: Medida,
    pub erro: Option<Medida>,
    pub leitura: Vec<String>,
}

fn num(v: &Value, chave: &str, padrao: Option<f64>, faixa: (f64, f64)) -> Result<f64, ErroApi> {
    match (&v[chave], padrao) {
        (Value::Null, Some(p)) => Ok(p),
        (x, _) => x.as_f64().filter(|x| (faixa.0..=faixa.1).contains(x)).ok_or_else(|| ErroApi::argumento(format!("`{chave}` é um número de {} a {}", faixa.0, faixa.1))),
    }
}

fn inteiro(v: &Value, chave: &str, padrao: usize, faixa: (usize, usize)) -> Result<usize, ErroApi> {
    match &v[chave] {
        Value::Null => Ok(padrao),
        x => x.as_u64().map(|x| x as usize).filter(|x| (faixa.0..=faixa.1).contains(x)).ok_or_else(|| ErroApi::argumento(format!("`{chave}` é um número inteiro de {} a {}", faixa.0, faixa.1))),
    }
}

fn opcional(v: &Value, chave: &str, faixa: (f64, f64)) -> Result<Option<f64>, ErroApi> {
    if v[chave].is_null() {
        return Ok(None);
    }
    num(v, chave, None, faixa).map(Some)
}

fn graus(x: f64) -> f64 {
    r3(x.to_degrees())
}

pub(super) fn r3(x: f64) -> f64 {
    let v = (x * 1e3).round() / 1e3;
    if v == 0. {
        0.
    } else {
        v
    }
}

fn falha(e: impl Into<String>) -> ErroApi {
    ErroApi::novo("barras", e)
}

/// Medidas em lista ou por nome.
fn medidas(args: &Value) -> Result<Option<Vec<f64>>, ErroApi> {
    let v = &args["medidas"];
    let l: Vec<Option<f64>> = match v {
        Value::Null => return Ok(None),
        Value::Array(l) if l.len() == 4 || l.len() == 5 => l.iter().map(Value::as_f64).collect(),
        Value::Object(o) => {
            let nomes: &[&str] = if o.contains_key("manivela") { &NOMES_4 } else { &NOMES_5 };
            if let Some(k) = o.keys().find(|k| !nomes.contains(&k.as_str())) {
                return Err(ErroApi::argumento(format!("`medidas` não tem '{k}'; use {}", nomes.join(", "))));
            }
            nomes.iter().map(|n| v[*n].as_f64()).collect()
        }
        _ => vec![None],
    };
    l.into_iter()
        .collect::<Option<Vec<f64>>>()
        .filter(|l| l.iter().all(|x| x.is_finite() && *x > 0. && *x <= 1e5))
        .map(Some)
        .ok_or_else(|| ErroApi::argumento(format!("`medidas` são comprimentos em mm maiores que zero: {{{}}} ou {{{}}}", NOMES_4.join(", "), NOMES_5.join(", "))))
}

fn quantas_barras(args: &Value) -> Result<usize, ErroApi> {
    let m = medidas(args)?.map(|m| m.len());
    match (args["barras"].as_u64(), m) {
        (None, m) if args["barras"].is_null() => Ok(m.unwrap_or(4)),
        (Some(n @ (4 | 5)), m) if m.is_none_or(|m| m == n as usize) => Ok(n as usize),
        (Some(4 | 5), _) => Err(ErroApi::argumento("`barras` e a quantidade de `medidas` não combinam")),
        _ => Err(ErroApi::argumento("`barras` é 4 ou 5")),
    }
}

/// Os três pares [entrada, saída], em graus.
fn pares(args: &Value) -> Result<Option<([f64; 3], [f64; 3])>, ErroApi> {
    if args["pares"].is_null() {
        return Ok(None);
    }
    let erro = || ErroApi::argumento("`pares` são três [entrada, saida] em graus: [[40, 90], [75, 105], [110, 130]]");
    let l = args["pares"].as_array().filter(|l| l.len() == 3).ok_or_else(erro)?;
    let (mut e, mut s) = ([0.; 3], [0.; 3]);
    for (i, p) in l.iter().enumerate() {
        let p = p.as_array().filter(|p| p.len() == 2).ok_or_else(erro)?;
        (e[i], s[i]) = (p[0].as_f64().ok_or_else(erro)?.to_radians(), p[1].as_f64().ok_or_else(erro)?.to_radians());
    }
    Ok(Some((e, s)))
}

fn pedido(args: &Value, base: f64) -> Result<Pedido, ErroApi> {
    let faixa = match &args["faixa"] {
        Value::Null => (0.1, 2.),
        v => match v.as_array().map(|l| l.iter().filter_map(Value::as_f64).collect::<Vec<_>>()).as_deref() {
            Some([a, b]) if *a >= 0.01 && a < b && *b <= 20. => (*a, *b),
            _ => return Err(ErroApi::argumento("`faixa` é [menor, maior] em múltiplos da base, como [0.1, 2]")),
        },
    };
    Ok(Pedido {
        curso: opcional(args, "curso", (1., 360.))?.map(f64::to_radians),
        razao_tempo: opcional(args, "razao_tempo", (1., 10.))?,
        transmissao: num(args, "transmissao_minima", Some(40.), (0., 89.))?.to_radians(),
        faixa,
        torcao: num(args, "torcao", Some(0.), (-180., 180.))?.to_radians(),
        s2: num(args, "s2", Some(0.), (-1e5, 1e5))? / base,
        s4: num(args, "s4", Some(0.), (-1e5, 1e5))? / base,
    })
}

fn medida_json(m: &Medida) -> Value {
    json!({ "media": r3(m.media), "desvio": r3(m.desvio), "min": r3(m.min), "max": r3(m.max) })
}

fn volta_json(v: &Volta) -> Value {
    json!({
        "da_a_volta": v.inteira, "fecha_pct": r3(v.fecha * 100.), "curso": graus(v.curso), "transmissao_minima": graus(v.transmissao_min),
        "razao_tempo": r3(v.razao_tempo), "velocidade_maxima": r3(v.razao_max),
    })
}

fn nomeadas(l: &[f64]) -> Value {
    let nomes: &[&str] = if l.len() == 4 { &NOMES_4 } else { &NOMES_5 };
    Value::Object(nomes.iter().zip(l).map(|(n, x)| (n.to_string(), json!(r3(*x)))).collect())
}

/// Torque que sai por unidade do que entra; `None` nos extremos do balancim, onde ele cresce sem limite.
pub(super) fn vantagem(p: &Posicao) -> Option<f64> {
    Some(p.vantagem()).filter(|v| v.is_finite() && v.abs() < 1e3)
}

fn leitura(e: &Escolha, v: &Volta, pedida: f64) -> Vec<String> {
    let mut l = vec![];
    if !v.inteira {
        l.push(format!("A manivela não dá a volta: o mecanismo fecha em {:.0}% das posições. Serve para vaivém, não para motor girando sempre para o mesmo lado.", v.fecha * 100.));
    }
    if v.transmissao_min < pedida {
        l.push(format!("A transmissão cai a {:.0}°. Perto dessa posição a biela empurra quase na direção do pino: a força nos pinos cresce e a folga pesa mais.", v.transmissao_min.to_degrees()));
    }
    if v.inteira && v.curso < 6.2 {
        l.push("Nos dois extremos do balancim a velocidade da saída é zero e a vantagem mecânica cresce muito: é o ponto de prensar, e também onde o motor não consegue ser movido pela carga.".into());
    }
    if e.plano() && barras4::classe(e.l) == Classe::PontoDeMudanca {
        l.push("As barras podem ficar todas em linha. Ali o balancim pode seguir para qualquer lado: mude uma das medidas.".into());
    }
    l
}

/// O mecanismo escolhido: medidas dadas, três pares de ângulos ou uma proposta do sorteio.
fn escolher(args: &Value) -> Result<(Escolha, Option<(Pedido, Estatistica, f64)>), ErroApi> {
    let dadas = medidas(args)?;
    let base = match &dadas {
        Some(m) => m[3],
        None => num(args, "base", Some(100.), (1., 1e5))?,
    };
    let p = pedido(args, base)?;
    let (s2, s4) = (p.s2 * base, p.s4 * base);
    let ramo = match &args["ramo"] {
        Value::Null => None,
        v => Some(v.as_bool().ok_or_else(|| ErroApi::argumento("`ramo` é true ou false: qual das duas montagens"))?),
    };
    let com = |l: [f64; 4], r: Option<bool>| {
        let q = Quatro::espacial(l, p.torcao, s2, s4);
        Escolha { l, ramo: ramo.or(r).unwrap_or_else(|| q.melhor_ramo()), torcao: p.torcao, s2, s4 }
    };
    if let Some(m) = dadas {
        let l: [f64; 4] = m.try_into().map_err(|_| ErroApi::argumento("são 4 medidas: manivela, acoplador, balancim e base"))?;
        return Ok((com(l, None), None));
    }
    if let Some((e, s)) = pares(args)? {
        if p.torcao != 0. || s2 != s4 {
            return Err(ErroApi::argumento("`pares` vale para o mecanismo plano: tire torcao, s2 e s4"));
        }
        let (l, r) = barras4::por_tres_posicoes(e, s, base).ok_or_else(|| falha("nenhum conjunto de barras passa por esses três pares do mesmo lado. Aproxime os ângulos de saída, ou some um mesmo valor a todos eles (é girar o balancim no eixo)"))?;
        return Ok((Escolha { l, ramo: r, torcao: 0., s2, s4 }, None));
    }
    let n = inteiro(args, "quantidade", 4000, (100, 200_000))?;
    let quantas = inteiro(args, "propostas", 5, (1, 20))?;
    let e = barras4::sortear(&p, n, quantas, inteiro(args, "semente", 1, (0, u32::MAX as usize))? as u64);
    let i = inteiro(args, "proposta", 1, (1, 20))?;
    let c = e.propostas.get(i - 1).ok_or_else(|| falha(if e.propostas.is_empty() { "nenhum mecanismo sorteado dá a volta: aumente `faixa`, `quantidade`, ou diminua s2 e s4".to_string() } else { format!("só há {} propostas", e.propostas.len()) }))?;
    let l = [c.barras[0], c.barras[1], c.barras[2], 1.].map(|x| x * base);
    Ok((com(l, Some(c.ramo)), Some((p, e, base))))
}

/// Estudo de quatro barras. Devolve a resposta e a página do relatório.
pub(crate) fn estudar(args: &Value) -> Result<(Value, String), ErroApi> {
    if quantas_barras(args)? == 5 {
        return estudar_cinco(args);
    }
    let (e, est) = escolher(args)?;
    let q = e.quatro();
    let volta = q.volta(e.ramo, 720);
    if volta.fecha == 0. {
        return Err(falha("com essas medidas as barras não se alcançam em posição nenhuma"));
    }
    let tol = num(args, "tolerancia", Some(0.1), (0., 1e3))?;
    let semente = inteiro(args, "semente", 1, (0, u32::MAX as usize))? as u64;
    let espalha = |e: &Escolha| barras4_pecas::curso_fabricado(e.l, e.torcao, e.s2, e.s4, e.ramo, tol, 300, semente);
    let pedida = num(args, "transmissao_minima", Some(40.), (0., 89.))?.to_radians();
    let s = Estudo {
        escolha: e,
        volta,
        tolerancia: tol,
        curso_fabricado: espalha(&e),
        erro: e.plano().then(|| barras4::tolerancia(e.l, e.ramo, tol, 300, semente)),
        leitura: leitura(&e, &volta, pedida),
        estatistica: est,
    };
    let n = inteiro(args, "posicoes", 24, (4, 720))?;
    let curvas: Vec<Value> = q
        .curva(e.ramo, n)
        .iter()
        .flatten()
        .map(|p| json!({ "entrada": graus(p.entrada), "saida": graus(p.saida), "velocidade": r3(p.razao), "transmissao": graus(p.transmissao), "vantagem": vantagem(p).map(r3) }))
        .collect();
    let mut escolhida = volta_json(&volta);
    escolhida["medidas"] = nomeadas(&e.l);
    escolhida["ramo"] = json!(e.ramo);
    escolhida["classe"] = if e.plano() { json!(barras4::classe(e.l).nome()) } else { Value::Null };
    escolhida["fabricacao"] = json!({ "tolerancia_mm": tol, "curso": medida_json(&s.curso_fabricado), "erro_da_saida": s.erro.as_ref().map(medida_json) });
    escolhida["curvas"] = json!(curvas);
    if e.torcao != 0. || e.s2 != 0. || e.s4 != 0. {
        escolhida["eixos"] = json!({ "torcao": graus(e.torcao), "s2": r3(e.s2), "s4": r3(e.s4) });
    }
    let mut v = json!({
        "escolhida": escolhida,
        "leitura": s.leitura,
        "unidades": "mm e graus; velocidade é a da saída para 1 da entrada; vantagem é o torque que sai para 1 que entra, sem atrito (nula nos extremos do balancim)",
    });
    if let Some((p, t, base)) = &s.estatistica {
        v["estatistica"] = json!({
            "sorteadas": t.sorteadas, "fecham": t.fecham, "dao_a_volta": t.inteiras, "passam_na_transmissao": t.boas,
            "classes": t.classes.iter().filter(|_| e.plano()).map(|(c, n)| json!({ "classe": c.nome(), "quantas": n })).collect::<Vec<_>>(),
            "curso": medida_json(&t.curso), "transmissao_minima": medida_json(&t.transmissao),
            "histograma_do_curso": t.histograma.iter().enumerate().map(|(i, n)| json!({ "de": i * 15, "ate": (i + 1) * 15, "quantas": n })).collect::<Vec<_>>(),
        });
        v["propostas"] = t
            .propostas
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let l = [c.barras[0], c.barras[1], c.barras[2], 1.].map(|x| x * base);
                let mut x = volta_json(&c.volta);
                x["proposta"] = json!(i + 1);
                x["medidas"] = nomeadas(&l);
                x["ramo"] = json!(c.ramo);
                x["curso_com_tolerancia"] = medida_json(&espalha(&Escolha { l, ramo: c.ramo, torcao: p.torcao, s2: p.s2 * base, s4: p.s4 * base }));
                x
            })
            .collect();
    }
    Ok((v, relatorio::pagina(&s)))
}

fn estudar_cinco(args: &Value) -> Result<(Value, String), ErroApi> {
    let l = cinco(args)?;
    let c = Cinco(l);
    let n = 72;
    let g = |i: usize| i as f64 * TAU / n as f64;
    let ramo = args["ramo"].as_bool().unwrap_or(true);
    let pts: Vec<[f64; 2]> = (0..n * n).filter_map(|k| c.ponta(g(k / n), g(k % n), ramo)).collect();
    if pts.is_empty() {
        return Err(falha("com essas medidas as barras não se alcançam: aumente barra_1 e barra_2"));
    }
    let lim = |i: usize| pts.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[i]), b.max(p[i])));
    let ((x0, x1), (y0, y1)) = (lim(0), lim(1));
    let fecha = pts.len() as f64 / (n * n) as f64;
    let v = json!({
        "escolhida": { "medidas": nomeadas(&l), "ramo": ramo, "fecha_pct": r3(fecha * 100.), "alcance_da_ponta": { "x": [r3(x0), r3(x1)], "y": [r3(y0), r3(y1)] } },
        "leitura": [if fecha > 0.999 { "As duas manivelas podem girar à vontade, em qualquer combinação." } else { "Nem toda combinação das duas manivelas fecha: limite as juntas ou aumente as barras do meio." }],
        "unidades": "mm; a ponta comum tem dois graus de liberdade e vai aonde as duas manivelas mandarem",
    });
    Ok((v, relatorio::pagina_cinco(&c, ramo, &pts, fecha)))
}

fn cinco(args: &Value) -> Result<[f64; 5], ErroApi> {
    let base = num(args, "base", Some(100.), (1., 1e5))?;
    // proporção em que as duas manivelas giram à vontade
    let l = medidas(args)?.unwrap_or_else(|| [0.4, 1., 1., 0.4, 1.].map(|x| x * base).to_vec());
    l.try_into().map_err(|_| ErroApi::argumento("são 5 medidas: manivela_1, barra_1, barra_2, manivela_2 e base"))
}

/// Gera as peças e a montagem; quem chama grava.
pub(crate) fn criar(args: &Value) -> Result<(Feito, Value), ErroApi> {
    let n = quantas_barras(args)?;
    let (barras, e) = if n == 5 {
        (cinco(args)?.to_vec(), None)
    } else {
        // milésimo de mm: medida de oficina, e a que fica escrita na peça
        let (mut e, _) = escolher(args)?;
        e.l = e.l.map(r3);
        (e.l.to_vec(), Some(e))
    };
    let mut m = Medidas::para(&barras);
    for (chave, campo) in [("largura", &mut m.largura), ("espessura", &mut m.espessura), ("pino", &mut m.pino)] {
        *campo = num(args, chave, Some(*campo), (0.1, 1e4))?;
    }
    m.folga = num(args, "folga", Some(m.folga), (0., 100.))?;
    m.em_pe = args["em_pe"].as_bool().unwrap_or(true);
    if let Some(x) = args["material"].as_str() {
        m.material = materiais::material(x).ok_or_else(|| ErroApi::argumento(format!("material '{x}' não está na tabela; use, por exemplo, Aço 1020, Aço 1045 ou Alumínio 6061")))?.nome.into();
    }
    let inicio = match &args["inicio"] {
        Value::Null => [None; 2],
        Value::Number(x) => [x.as_f64().map(f64::to_radians), None],
        Value::Array(l) if l.len() == 2 && n == 5 && l.iter().all(Value::is_number) => [0, 1].map(|i| l[i].as_f64().map(f64::to_radians)),
        _ => return Err(ErroApi::argumento("`inicio` é o ângulo da manivela em graus, ou [manivela_1, manivela_2] com 5 barras")),
    };
    let prefixo = args["prefixo"].as_str().unwrap_or("").to_string();
    let padrao = if n == 5 { "Cinco barras" } else { "Quatro barras" };
    let r = Receita {
        nome: args["nome"].as_str().unwrap_or(padrao).into(),
        torcao: e.map_or(num(args, "torcao", Some(0.), (-180., 180.))?.to_radians(), |e| e.torcao),
        s2: e.map_or(num(args, "s2", Some(0.), (-1e5, 1e5))?, |e| e.s2),
        s4: e.map_or(num(args, "s4", Some(0.), (-1e5, 1e5))?, |e| e.s4),
        ramo: e.map_or(args["ramo"].as_bool().unwrap_or(true), |e| e.ramo),
        barras,
        inicio,
        medidas: m,
        prefixo,
    };
    let f = barras4_pecas::criar(&r).map_err(falha)?;
    let cruzado = e.is_some_and(|e| !e.plano());
    let juntas = if n == 5 {
        "revolução nos dois motores e entre a barra 2 e a manivela 2, cilíndrica entre a manivela 1 e a barra 1, esférica na ponta comum. Com cinco revoluções paralelas haveria apoio sobrando; assim cada reação é única"
    } else if cruzado {
        "revolução nos dois eixos fixos e rótula nas duas pontas do acoplador. O segundo grau de liberdade é o giro do acoplador em torno dele mesmo: não muda a saída"
    } else {
        "revolução no motor e na saída, cilíndrica entre a manivela e o acoplador, esférica entre o acoplador e o balancim. Com quatro revoluções paralelas haveria três apoios sobrando; assim o mecanismo é isostático e cada reação é única"
    };
    let g = &r.medidas;
    let v = json!({
        "medidas": nomeadas(&r.barras), "ramo": r.ramo,
        "secao": { "largura": g.largura, "espessura": g.espessura, "pino": g.pino, "folga": g.folga, "material": g.material },
        "inicio": f.inicio.iter().take(if n == 5 { 2 } else { 1 }).map(|a| graus(*a)).collect::<Vec<_>>(),
        "graus_de_liberdade": f.graus,
        "juntas_usadas": juntas,
        "pinos": "lisos, sem cabeça nem anel de trava: escolha a retenção antes de fabricar",
        "proximo": "simular_mecanismo com comandos na junta do motor (lei em graus, a partir de `inicio`) e esforcos na saída; conferir_interferencia com varrer; tensao_no_mecanismo por peça",
    });
    Ok((f, v))
}

impl Montagem {
    /// Montagem gerada, com os nomes curtos que o gerador deu.
    pub(crate) fn de_barras(f: &Feito) -> Montagem {
        let ids = f.componentes.iter().chain(&f.juntas).map(|(n, id)| (n.to_string(), *id)).collect();
        Montagem { asm: f.asm.clone(), ids }
    }
}

/// Casas que o relatório mostra.
pub(super) fn virgula(x: f64, casas: usize) -> String {
    let s = format!("{x:.casas$}").replace('.', ",");
    if s.trim_start_matches('-').chars().all(|c| c == '0' || c == ',') {
        s.trim_start_matches('-').into()
    } else {
        s
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn medidas_em_lista_ou_por_nome() {
        let a = medidas(&json!({ "medidas": [40, 120, 80, 100] })).unwrap();
        let b = medidas(&json!({ "medidas": { "manivela": 40, "acoplador": 120, "balancim": 80, "base": 100 } })).unwrap();
        assert_eq!(a, b);
        assert!(medidas(&json!({ "medidas": [40, 120, 80] })).is_err());
        assert!(medidas(&json!({ "medidas": { "manivela": 40, "biela": 1 } })).is_err());
    }

    #[test]
    fn estudo_traz_tabela_curvas_e_pagina_completa() {
        let (v, h) = estudar(&json!({ "curso": 60, "razao_tempo": 1.2, "base": 200, "quantidade": 2000 })).unwrap();
        assert_eq!(v["propostas"].as_array().unwrap().len(), 5);
        assert!((v["escolhida"]["curso"].as_f64().unwrap() - 60.).abs() < 3., "{}", v["escolhida"]);
        assert_eq!(v["escolhida"]["medidas"]["base"], 200.);
        assert_eq!(v["escolhida"]["curvas"].as_array().unwrap().len(), 24);
        assert!(h.starts_with("<!DOCTYPE html>") && h.trim_end().ends_with("</html>"));
        assert!(h.contains("prefers-color-scheme") && !h.contains("http://") && !h.contains("https://") && !h.contains("NaN"));
    }

    #[test]
    fn tres_pares_passam_pelos_angulos_pedidos() {
        let (v, _) = estudar(&json!({ "pares": [[40, 90], [75, 105], [110, 130]], "base": 200, "posicoes": 360 })).unwrap();
        let c = v["escolhida"]["curvas"].as_array().unwrap();
        for (e, s) in [(40., 90.), (75., 105.), (110., 130.)] {
            let p = c.iter().find(|p| p["entrada"] == json!(e)).unwrap();
            let d = (p["saida"].as_f64().unwrap() - s).rem_euclid(360.);
            assert!(d.min(360. - d) < 0.01, "{p}");
        }
    }

    #[test]
    fn cinco_barras_mostra_o_alcance() {
        let (v, h) = estudar(&json!({ "barras": 5 })).unwrap();
        assert_eq!(v["escolhida"]["fecha_pct"], 100.);
        assert!(h.contains("<svg"));
        assert!(estudar(&json!({ "barras": 5, "medidas": [1, 2, 3, 4] })).is_err());
    }
}
