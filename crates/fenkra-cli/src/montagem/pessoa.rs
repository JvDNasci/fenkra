// SPDX-License-Identifier: LGPL-2.1-or-later
//! Uma pessoa usando o projeto, pela sessão (B676): o roteiro em JSON vira ações, cada corpo faz o roteiro
//! inteiro e o primeiro fica guardado na montagem com a animação. As contas são de
//! `fenkra_montagem::ergonomia`.

use super::juntas::GRAUS;
use super::{xyz, Montagem};
use crate::{r6, ErroApi};
use fenkra_core::Id;
use fenkra_montagem::ergonomia::conferir::{conferir, Cena};
use fenkra_montagem::ergonomia::corpo::{DIR, ESQ};
use fenkra_montagem::ergonomia::medidas::{Percentil, Sexo};
use fenkra_montagem::ergonomia::pecas::{caminho_do_ponto, no_tempo};
use fenkra_montagem::ergonomia::relatorio::{Idioma, AVISO};
use fenkra_montagem::ergonomia::relatorio_pessoa::{conclusoes, pagina, Pessoa};
use fenkra_montagem::ergonomia::roteiro::{simular, Acao, Escada, Etapa, Passagem};
use fenkra_montagem::ergonomia::{Lugar, Manequim};
use fenkra_montagem::kin::{medir_grau, Grau};
use fenkra_montagem::load::PartCache;
use fenkra_montagem::V3;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub(crate) const CAMPOS: &[&str] = &["nome", "inicio", "roteiro", "corpos", "relatorio", "sobrescrever"];

/// Ação, nome que aparece quando a pessoa não deu um, e os campos que ela aceita.
static ACOES: [(&str, &str, &[&str]); 12] = [
    ("andar", "Andar", &["ate", "giro", "sem_virar"]),
    ("virar", "Virar", &["giro"]),
    ("subir", "Subir a escada", &["escada"]),
    ("descer", "Descer a escada", &["escada", "de_frente"]),
    ("porta", "Abrir a porta", &["junta", "grau", "componente", "pega", "de", "ate", "mao", "tempo", "caminho", "giro", "trinco", "segurar"]),
    ("soltar_porta", "Soltar a porta", &["junta", "grau", "curva", "ate", "tempo"]),
    ("apoiar", "Apoiar as mãos", &["mao_esquerda", "mao_direita", "tempo", "tronco"]),
    ("alcancar", "Alcançar", &["mao_esquerda", "mao_direita", "tempo", "tronco"]),
    ("agachar", "Agachar", &["tempo", "mao_esquerda", "mao_direita"]),
    ("ajoelhar", "Ajoelhar", &["tempo", "joelho", "mao_esquerda", "mao_direita"]),
    ("inclinar", "Inclinar o tronco", &["graus", "tempo"]),
    ("esperar", "Esperar", &["tempo"]),
];

fn falha(e: String) -> ErroApi {
    ErroApi::novo("pessoa", e)
}

fn num(v: &Value, chave: &str, padrao: Option<f64>) -> Result<f64, ErroApi> {
    match (&v[chave], padrao) {
        (Value::Null, Some(p)) => Ok(p),
        (x, _) => x.as_f64().ok_or_else(|| ErroApi::argumento(format!("`{chave}` é um número"))),
    }
}

/// Segundos de uma ação mantida.
fn tempo(v: &Value, padrao: f64) -> Result<f64, ErroApi> {
    let t = num(v, "tempo", Some(padrao))?;
    (0. ..=300.).contains(&t).then_some(t).ok_or_else(|| ErroApi::argumento("`tempo` é em segundos, de 0 a 300"))
}

fn opcional(v: &Value, chave: &str) -> Result<Option<f64>, ErroApi> {
    if v[chave].is_null() {
        return Ok(None);
    }
    num(v, chave, None).map(Some)
}

fn liga(v: &Value, chave: &str) -> Result<bool, ErroApi> {
    match &v[chave] {
        Value::Null => Ok(false),
        x => x.as_bool().ok_or_else(|| ErroApi::argumento(format!("`{chave}` é true ou false"))),
    }
}

fn xy(v: &Value, chave: &str) -> Result<[f64; 2], ErroApi> {
    match v.as_array().map(Vec::as_slice) {
        Some([a, b]) => a.as_f64().zip(b.as_f64()).map(|(a, b)| [a, b]),
        _ => None,
    }
    .ok_or_else(|| ErroApi::argumento(format!("`{chave}` é um ponto do piso [x, y]")))
}

fn lista<'a>(v: &'a Value, chave: &str) -> Result<&'a [Value], ErroApi> {
    match &v[chave] {
        Value::Null => Ok(&[]),
        Value::Array(l) => Ok(l),
        _ => Err(ErroApi::argumento(format!("`{chave}` é uma lista"))),
    }
}

fn lado(v: &Value, chave: &str, padrao: usize) -> Result<usize, ErroApi> {
    match v[chave].as_str() {
        None if v[chave].is_null() => Ok(padrao),
        Some("direita" | "direito") => Ok(DIR),
        Some("esquerda" | "esquerdo") => Ok(ESQ),
        _ => Err(ErroApi::argumento(format!("`{chave}` é esquerda ou direita"))),
    }
}

fn maos(v: &Value) -> Result<[Option<V3>; 2], ErroApi> {
    let uma = |chave: &str| -> Result<Option<V3>, ErroApi> {
        if v[chave].is_null() {
            return Ok(None);
        }
        xyz(&v[chave], chave).map(Some)
    };
    let mut p = [None; 2];
    p[ESQ] = uma("mao_esquerda")?;
    p[DIR] = uma("mao_direita")?;
    Ok(p)
}

fn escada(v: &Value) -> Result<Escada, ErroApi> {
    if let Some(c) = v.as_object().and_then(|o| o.keys().find(|c| !["degraus", "chegada", "chao", "profundidade", "corrimao_esquerdo", "corrimao_direito"].contains(&c.as_str()))) {
        return Err(ErroApi::argumento(format!("`escada` não tem o campo `{c}`; use degraus, chegada, chao, profundidade, corrimao_esquerdo e corrimao_direito")));
    }
    let corrimao = |chave: &str| -> Result<Option<[V3; 2]>, ErroApi> {
        match v[chave].as_array().map(Vec::as_slice) {
            None if v[chave].is_null() => Ok(None),
            Some([a, b]) => Ok(Some([xyz(a, chave)?, xyz(b, chave)?])),
            _ => Err(ErroApi::argumento(format!("`{chave}` são dois pontos do eixo do tubo, o de baixo e o de cima"))),
        }
    };
    Ok(Escada {
        degraus: lista(v, "degraus")?.iter().map(|d| xyz(d, "degraus")).collect::<Result<_, _>>()?,
        chegada: xyz(&v["chegada"], "chegada")?,
        chao: num(v, "chao", Some(0.))?,
        profundidade: num(v, "profundidade", None)?,
        corrimao: [corrimao("corrimao_esquerdo")?, corrimao("corrimao_direito")?],
    })
}

fn corpo(v: &Value) -> Result<(Sexo, Percentil), ErroApi> {
    let s = match v["sexo"].as_str() {
        Some("feminino") => Sexo::Feminino,
        Some("masculino") => Sexo::Masculino,
        _ => return Err(ErroApi::argumento("em `corpos`, `sexo` é feminino ou masculino")),
    };
    let p = match v["percentil"].as_i64() {
        Some(5) => Percentil::P5,
        Some(50) => Percentil::P50,
        Some(95) => Percentil::P95,
        _ => return Err(ErroApi::argumento("em `corpos`, `percentil` é 5, 50 ou 95")),
    };
    Ok((s, p))
}

/// O que o roteiro lembra de uma ação para a outra.
#[derive(Default)]
struct Lembra {
    escada: Option<Escada>,
    /// valor em que cada junta ficou
    juntas: Vec<(Id, Grau, f64)>,
}

impl Lembra {
    fn valor(&self, j: Id, g: Grau) -> Option<f64> {
        self.juntas.iter().rev().find(|x| x.0 == j && x.1 == g).map(|x| x.2)
    }
}

impl Montagem {
    fn grau_da_pessoa(&self, v: &Value) -> Result<(Id, Grau, f64), ErroApi> {
        let id = self.junta(v, "junta")?;
        let sem = || ErroApi::novo("junta", format!("a junta {} não gira nem corre assim: a pessoa só leva giro ou curso", self.nome_de(id)));
        let j = self.asm.joints.iter().find(|j| j.id == id).ok_or_else(sem)?;
        let vale = |g: &Grau| matches!(g, Grau::Giro | Grau::Curso) && j.kind.graus().contains(g);
        let g = match v["grau"].as_str() {
            None => j.kind.graus().iter().copied().find(vale),
            Some(n) => GRAUS.iter().find(|(x, g)| *x == n && vale(g)).map(|(_, g)| *g),
        }
        .ok_or_else(sem)?;
        let (a, b) = self.asm.lugar(j.a.comp).zip(self.asm.lugar(j.b.comp)).ok_or_else(sem)?;
        Ok((id, g, medir_grau(j, g, &a, &b)))
    }

    fn passagem(&self, v: &Value, l: &mut Lembra) -> Result<Passagem, ErroApi> {
        let (junta, grau, agora) = self.grau_da_pessoa(v)?;
        let de = num(v, "de", Some(l.valor(junta, grau).unwrap_or(agora)))?;
        let ate = num(v, "ate", None)?;
        let comp = match (v["componente"].is_null(), self.asm.joints.iter().find(|j| j.id == junta)) {
            (false, _) => self.componente(v, "componente")?,
            // sem dizer a peça, é a que se move com a junta
            (true, Some(j)) if self.asm.node(j.b.comp).is_some_and(|n| n.fixed) => j.a.comp,
            (true, Some(j)) => j.b.comp,
            (true, None) => return Err(ErroApi::novo("junta", "a junta não existe mais")),
        };
        let pontos = caminho_do_ponto(&self.asm, junta, grau, comp, xyz(&v["pega"], "pega")?, de, ate).map_err(falha)?;
        l.juntas.push((junta, grau, ate));
        let trinco = if v["trinco"].is_null() {
            None
        } else {
            let t = &v["trinco"];
            let (j, g, parado) = self.grau_da_pessoa(t)?;
            Some((j, g, parado, num(t, "valor", None)?))
        };
        Ok(Passagem {
            junta,
            grau,
            pontos,
            mao: lado(v, "mao", DIR)?,
            tempo: tempo(v, 2.)?,
            caminho: lista(v, "caminho")?.iter().map(|p| xy(p, "caminho")).collect::<Result<_, _>>()?,
            giro: opcional(v, "giro")?,
            trinco,
            soltar: !liga(v, "segurar")?,
        })
    }

    fn acao(&self, v: &Value, l: &mut Lembra) -> Result<Etapa, ErroApi> {
        let nomes = || ACOES.map(|a| a.0).join(", ");
        let Some(tipo) = v["acao"].as_str() else { return Err(ErroApi::argumento(format!("cada passo do roteiro tem `acao`: {}", nomes()))) };
        let Some((_, nome, campos)) = ACOES.iter().find(|a| a.0 == tipo) else { return Err(ErroApi::argumento(format!("a ação '{tipo}' não existe; use {}", nomes()))) };
        if let Some(c) = v.as_object().and_then(|o| o.keys().find(|c| !["acao", "nome"].contains(&c.as_str()) && !campos.contains(&c.as_str()))) {
            return Err(ErroApi::argumento(format!("`{tipo}` não tem o campo `{c}`; use {}", campos.join(", "))));
        }
        if matches!(tipo, "subir" | "descer") && !v["escada"].is_null() {
            l.escada = Some(escada(&v["escada"])?);
        }
        let a_escada = |l: &Lembra| l.escada.clone().ok_or_else(|| ErroApi::argumento("falta `escada`: degraus, chegada, profundidade e corrimãos. Depois da primeira vez, ela é lembrada"));
        let acao = match tipo {
            "andar" => Acao::Andar { ate: xy(&v["ate"], "ate")?, giro: opcional(v, "giro")?, sem_virar: liga(v, "sem_virar")? },
            "virar" => Acao::Virar { giro: num(v, "giro", None)? },
            "subir" => Acao::Subir(a_escada(l)?),
            "descer" => Acao::Descer { escada: a_escada(l)?, de_frente: liga(v, "de_frente")? },
            "porta" => Acao::Passar(self.passagem(v, l)?),
            "soltar_porta" => {
                let (junta, grau, agora) = self.grau_da_pessoa(v)?;
                let de = l.valor(junta, grau).unwrap_or(agora);
                let curva: Vec<(f64, f64)> = if v["curva"].is_null() {
                    // sem a curva da simulação do mecanismo, vai devagar no começo e depressa no fim, como quem cai
                    let (ate, t) = (num(v, "ate", None)?, tempo(v, 2.)?.max(0.1));
                    (0..=20).map(|k| k as f64 / 20.).map(|u| (t * u, de + (ate - de) * u * u)).collect()
                } else {
                    lista(v, "curva")?.iter().map(|p| xy(p, "curva").map(|[t, x]| (t, x))).collect::<Result<_, _>>().map_err(|_| ErroApi::argumento("`curva` é uma lista de [segundos, valor da junta]"))?
                };
                if let Some(u) = curva.last() {
                    l.juntas.push((junta, grau, u.1));
                }
                Acao::MoverSozinha { junta, grau, curva }
            }
            "apoiar" | "alcancar" => {
                let pontos = maos(v)?;
                if pontos == [None; 2] {
                    return Err(ErroApi::argumento(format!("`{tipo}` precisa de `mao_esquerda`, `mao_direita` ou das duas, em [x, y, z]")));
                }
                Acao::Maos { pontos, tempo: tempo(v, 3.)?, tronco: num(v, "tronco", Some(0.))? }
            }
            "agachar" => Acao::Agachar { tempo: tempo(v, 3.)?, pontos: maos(v)? },
            "ajoelhar" => Acao::Ajoelhar { tempo: tempo(v, 3.)?, joelho: lado(v, "joelho", DIR)?, pontos: maos(v)? },
            "inclinar" => Acao::Inclinar { graus: num(v, "graus", None)?, tempo: tempo(v, 3.)? },
            _ => Acao::Esperar { tempo: tempo(v, 1.)? },
        };
        Ok(Etapa { nome: v["nome"].as_str().filter(|n| !n.trim().is_empty()).unwrap_or(nome).to_string(), acao })
    }

    /// Simula, guarda o primeiro corpo na montagem e devolve o resumo. `gravar` recebe a página pronta.
    pub fn simular_pessoa(&mut self, raiz: &Path, args: &Value, gravar: impl FnOnce(&str) -> Result<Option<PathBuf>, ErroApi>) -> Result<Value, ErroApi> {
        let nome = args["nome"].as_str().filter(|n| !n.trim().is_empty()).unwrap_or("Operador");
        let ini = &args["inicio"];
        let lugar = Lugar { pos: xyz(&ini["ponto"], "inicio.ponto")?, giro: num(ini, "giro", Some(0.))? };
        let mut lembra = Lembra::default();
        let mut etapas = vec![];
        for (i, v) in lista(args, "roteiro")?.iter().enumerate() {
            etapas.push(self.acao(v, &mut lembra).map_err(|e| ErroApi { mensagem: format!("passo {} do roteiro: {}", i + 1, e.mensagem), ..e })?);
        }
        let mut corpos = lista(args, "corpos")?.iter().map(corpo).collect::<Result<Vec<_>, _>>()?;
        if corpos.is_empty() {
            corpos = vec![(Sexo::Masculino, Percentil::P50), (Sexo::Feminino, Percentil::P5), (Sexo::Masculino, Percentil::P95)];
        }
        if corpos.len() > 6 {
            return Err(ErroApi::argumento("`corpos` aceita até 6"));
        }
        let cena = Cena::da_montagem(&self.asm, Some(raiz), &mut PartCache::default()).map_err(falha)?;
        let mut pessoas = vec![];
        let mut animacoes = vec![];
        for (sexo, p) in corpos {
            let mut manequim = Manequim::novo(Id(0), nome.to_string(), sexo, p);
            manequim.lugar = lugar;
            let movimento = simular(&manequim.medidas, &lugar, &etapas).map_err(falha)?;
            let animacao = movimento.animacao();
            let pecas = no_tempo(&self.asm, &animacao).map_err(falha)?;
            let avaliacao = conferir(&manequim, &movimento, &cena, &pecas);
            pessoas.push(Pessoa { manequim, movimento, pecas, avaliacao });
            animacoes.push(animacao);
        }
        let id = Idioma { t: &|s: &str| s.to_string(), virgula: true };
        let achados = conclusoes(&pessoas, &id);
        let relatorio = gravar(&pagina(&self.asm.name, &pessoas, &cena, &id))?;

        let principal = &pessoas[0];
        // a mesma pessoa simulada de novo troca a anterior; manequim posto à mão com esse nome fica
        self.asm.manequins.retain(|m| m.nome != nome || m.animacao.marcas.is_empty());
        let novo = self.asm.novo_manequim(nome, principal.manequim.sexo, principal.manequim.percentil.unwrap_or(Percentil::P50), lugar.pos);
        let quadros = animacoes[0].quadros.len();
        if let Some(m) = self.asm.manequim_mut(novo) {
            if let Some(q) = animacoes[0].quadros.first() {
                (m.postura, m.lugar) = (q.postura, q.lugar);
            }
            m.animacao = animacoes.swap_remove(0);
        }
        let quem = |p: &Pessoa| p.quem(id.t);
        let peso = |p: u8| ["bom_saber", "atrapalha", "impede"][usize::from(p.min(2))];
        let mut v = json!({
            "manequim": self.asm.manequim(novo).map(|m| m.nome.clone()),
            "duracao": r6(principal.avaliacao.duracao),
            "quadros": quadros,
            "corpos": pessoas.iter().map(|p| json!({
                "corpo": quem(p),
                "pior_rula": p.avaliacao.pior_rula(),
                "pior_reba": p.avaliacao.pior_reba(),
                "tempo_em_postura_ruim": r1(p.avaliacao.tempo_ruim()),
                "choques": p.avaliacao.choques(),
            })).collect::<Vec<_>>(),
            "acoes": principal.avaliacao.etapas.iter().map(|e| json!({ "nome": e.nome, "inicio": r1(e.inicio), "fim": r1(e.fim), "rula": e.rula.0, "reba": e.reba.0, "choques": e.choques.iter().map(|c| json!({ "peca": c.peca, "parte": c.parte.nome(), "entra": r1(c.quanto), "t": r1(c.t), "onde": c.onde.map(r1) })).collect::<Vec<_>>() })).collect::<Vec<_>>(),
            "conclusoes": achados.iter().map(|c| json!({ "gravidade": peso(c.peso), "acao": c.etapa, "o_que": c.texto, "medida": c.medida })).collect::<Vec<_>>(),
            "aviso": AVISO,
        });
        if !cena.sem_conferir.is_empty() {
            v["pecas_sem_conferir"] = json!(cena.sem_conferir);
        }
        if let Some(r) = relatorio {
            v["relatorio"] = json!(r);
        }
        let falhas = pessoas.iter().map(|p| p.pecas.falhas).max().unwrap_or(0);
        if falhas > 0 {
            v["pecas_que_nao_fecharam"] = json!({ "instantes": falhas, "o_que_fazer": "a montagem não resolve a junta nesses valores: confira os limites e o que mais prende a peça" });
        }
        Ok(v)
    }
}

fn r1(x: f64) -> f64 {
    (x * 10.).round() / 10.
}

#[cfg(test)]
mod testes {
    use super::*;
    use fenkra_montagem::kin::{JFrame, JRef, JointKind};
    use fenkra_montagem::{NodeKind, Placement};

    /// Batente fixo (o primeiro componente) e folha que gira em Z, sem sólido: basta para o roteiro.
    fn montagem() -> Montagem {
        let mut m = Montagem::nova("Porta");
        let batente = m.asm.add_component("Batente", NodeKind::Part { path: "batente.fkp".into() }, Placement::default(), None);
        let folha = m.asm.add_component("Folha", NodeKind::Part { path: "folha.fkp".into() }, Placement::default(), None);
        let eixo = JFrame::from_axis([1500., 0., 0.], [0., 0., 1.]);
        let j = m.asm.add_joint(JointKind::Revolute, JRef { comp: batente, frame: eixo }, JRef { comp: folha, frame: eixo });
        m.ids = vec![("c1".into(), batente), ("c2".into(), folha), ("j1".into(), j)];
        m
    }

    fn roda(m: &mut Montagem, args: Value) -> Result<Value, ErroApi> {
        m.simular_pessoa(Path::new("."), &args, |h| {
            assert!(h.starts_with("<!DOCTYPE html>"));
            Ok(None)
        })
    }

    #[test]
    fn roteiro_em_json_vira_manequim_com_animacao_e_porta() {
        let mut m = montagem();
        let args = json!({
            "nome": "Ana", "inicio": { "ponto": [0, 700, 0] }, "corpos": [{ "sexo": "feminino", "percentil": 5 }],
            "roteiro": [
                { "acao": "andar", "ate": [1100, 700], "giro": 0 },
                { "acao": "porta", "junta": "j1", "pega": [1500, 700, 1000], "ate": 40, "mao": "direita" },
                { "acao": "soltar_porta", "junta": "j1", "ate": 0, "tempo": 1 },
                { "acao": "agachar", "nome": "Pegar a caixa", "tempo": 2 },
            ],
        });
        let v = roda(&mut m, args.clone()).unwrap();
        assert_eq!((v["acoes"].as_array().unwrap().len(), v["acoes"][3]["nome"].as_str()), (4, Some("Pegar a caixa")));
        assert!(v["pecas_que_nao_fecharam"].is_null(), "{v}");
        // os arquivos deste teste não existem: a resposta diz que ninguém mediu choque com essas peças
        assert_eq!(v["pecas_sem_conferir"], json!(["Batente", "Folha"]));
        let man = &m.asm.manequins[0];
        assert_eq!((man.nome.as_str(), man.animacao.marcas.len(), man.animacao.trilhas.len()), ("Ana", 4, 1));
        assert!((man.animacao.trilhas[0].valor(999.).unwrap()).abs() < 1e-9, "a porta volta a fechar");
        // de novo: troca a Ana simulada, não cria outra
        roda(&mut m, args).unwrap();
        assert_eq!(m.asm.manequins.len(), 1);
    }

    #[test]
    fn erro_do_roteiro_diz_o_passo() {
        let mut m = montagem();
        let mut erro = |r: Value| roda(&mut m, json!({ "inicio": { "ponto": [0, 0, 0] }, "roteiro": r })).unwrap_err().mensagem;
        assert!(erro(json!([{ "acao": "voar" }])).contains("passo 1"));
        assert!(erro(json!([{ "acao": "esperar" }, { "acao": "andar", "para": [1, 2] }])).contains("`para`"));
        assert!(erro(json!([{ "acao": "subir" }])).contains("escada"));
        assert!(erro(json!([{ "acao": "porta", "junta": "j9", "pega": [0, 0, 0], "ate": 1 }])).contains("j9"));
        assert!(erro(json!([])).contains("vazio"));
    }
}
