// SPDX-License-Identifier: LGPL-2.1-or-later
//! Simulação do mecanismo com forças pela sessão. A conta é de `fenkra_montagem::dinamica`.

use super::juntas::{nome_do_grau, GRAUS};
use super::{valor, xyz, Formas, Montagem};
use crate::{r6v, ErroApi};
use fenkra_core::{Document, Id};
use fenkra_montagem::dinamica::{self, AtritoJunta, Cenario, Contato, EsforcoJunta, EstadoJunta, ForcaPonto, Instante};
use fenkra_montagem::kin::Grau;
use fenkra_montagem::{norm, NodeKind};
use fenkra_montagem::tensao::{self, Origens, Tensao};
use serde_json::{json, Value};
use std::collections::HashSet;

/// Três casas bastam para graus, mm, N e N·m, e a resposta fica curta.
pub(super) fn r3(x: f64) -> f64 {
    let v = (x * 1e3).round() / 1e3;
    if v == 0. {
        0.
    } else {
        v
    }
}

pub(super) fn lista<'a>(args: &'a Value, chave: &str) -> Result<&'a [Value], ErroApi> {
    match &args[chave] {
        Value::Null => Ok(&[]),
        Value::Array(l) => Ok(l),
        _ => Err(ErroApi::argumento(format!("`{chave}` é uma lista"))),
    }
}

pub(super) fn numero(v: &Value, chave: &str, padrao: Option<f64>, faixa: (f64, f64)) -> Result<f64, ErroApi> {
    match (&v[chave], padrao) {
        (Value::Null, Some(p)) => Ok(p),
        (x, _) => x.as_f64().filter(|x| (faixa.0..=faixa.1).contains(x)).ok_or_else(|| ErroApi::argumento(format!("`{chave}` é um número de {} a {}", faixa.0, faixa.1))),
    }
}

fn falha(e: String) -> ErroApi {
    ErroApi::novo("mecanismo", e)
}

impl Montagem {
    /// Giro ou curso de uma junta: os graus que recebem torque, força ou comando.
    fn grau_com_forca(&self, v: &Value) -> Result<(Id, Grau), ErroApi> {
        let id = self.junta(v, "junta")?;
        let graus = self.asm.joints.iter().find(|j| j.id == id).map_or(&[][..], |j| j.kind.graus());
        let vale = |g: &Grau| matches!(g, Grau::Giro | Grau::Curso) && graus.contains(g);
        let g = match v["grau"].as_str() {
            None => graus.iter().copied().find(vale),
            Some(n) => GRAUS.iter().find(|(x, g)| *x == n && vale(g)).map(|(_, g)| *g),
        };
        g.map(|g| (id, g)).ok_or_else(|| ErroApi::novo("junta", format!("a junta {} não tem esse giro ou curso", self.nome_de(id))))
    }

    pub(super) fn cenario(&self, args: &Value) -> Result<Cenario, ErroApi> {
        let mut ce = Cenario { passo: numero(args, "passo", Some(5e-4), (1e-6, 0.02))?, ..Default::default() };
        if !args["gravidade"].is_null() {
            ce.gravidade = xyz(&args["gravidade"], "gravidade")?.map(|x| x * 1e3);
        }
        for v in lista(args, "esforcos")? {
            let (junta, grau) = self.grau_com_forca(v)?;
            ce.esforcos.push(EsforcoJunta { junta, grau, formula: valor(&v["valor"], "valor")? });
        }
        for v in lista(args, "forcas")? {
            let f = v["forca"].as_array().filter(|l| l.len() == 3).ok_or_else(|| ErroApi::argumento("`forca` é [x, y, z] em N"))?;
            ce.forcas.push(ForcaPonto { comp: self.componente(v, "componente")?, ponto: xyz(&v["ponto"], "ponto")?, forca: [valor(&f[0], "forca")?, valor(&f[1], "forca")?, valor(&f[2], "forca")?] });
        }
        for v in lista(args, "atritos")? {
            ce.atritos.push(AtritoJunta { junta: self.junta(v, "junta")?, mi: numero(v, "mi", None, (0., 5.))?, raio: numero(v, "raio", Some(0.), (0., 1e6))? });
        }
        for v in lista(args, "contatos")? {
            let (a, b) = (self.componente(v, "a")?, self.componente(v, "b")?);
            if a == b {
                return Err(ErroApi::argumento("`a` e `b` são o mesmo componente"));
            }
            ce.contatos.push(Contato { a, b, atrito: numero(v, "atrito", Some(0.), (0., 5.))?, restituicao: numero(v, "restituicao", Some(0.), (0., 1.))? });
        }
        for v in lista(args, "inicio")? {
            let (j, g) = self.grau_com_forca(v)?;
            ce.inicio.push((j, g, numero(v, "velocidade", None, (-1e6, 1e6))?));
        }
        Ok(ce)
    }

    fn junta_no_instante(&self, id: Id, e: &EstadoJunta) -> Value {
        let mut v = json!({ "forca": r3(norm(e.forca)), "momento": r3(norm(e.momento)) });
        let Some(j) = self.asm.joints.iter().find(|j| j.id == id) else { return v };
        for g in j.kind.graus() {
            match g {
                Grau::Giro => {
                    v["giro"] = json!(r3(e.giro));
                    v["vel_giro"] = json!(r3(e.vel_giro));
                }
                Grau::Curso => {
                    v["curso"] = json!(r3(e.curso));
                    v["vel_curso"] = json!(r3(e.vel_curso));
                }
                _ => {}
            }
        }
        for (k, x) in [("comando", e.comando), ("batente", e.batente)] {
            if x.abs() > 1e-4 {
                v[k] = json!(r3(x));
            }
        }
        v
    }

    fn instante(&self, i: &Instante) -> Value {
        let mut js = json!({});
        for j in self.asm.joints.iter() {
            if let Some(e) = i.juntas.get(&j.id) {
                js[self.nome_de(j.id)] = self.junta_no_instante(j.id, e);
            }
        }
        let mut v = json!({ "t": r3(i.t), "juntas": js });
        if !i.contatos.is_empty() {
            v["contatos"] = i.contatos.iter().map(|c| json!({ "a": self.nome_de(c.a), "b": self.nome_de(c.b), "forca": r6v(c.forca).map(r3), "ponto": r6v(c.ponto).map(r3) })).collect();
        }
        v
    }

    /// Cenário do pedido com a massa e a malha de contato das peças; devolve também as massas por nome.
    fn cenario_pesado(&self, formas: &Formas, doc: &impl Fn(&str) -> Result<Document, ErroApi>, args: &Value) -> Result<(Cenario, Value), ErroApi> {
        let mut ce = self.cenario(args)?;
        let toca: HashSet<Id> = ce.contatos.iter().flat_map(|c| [c.a, c.b]).collect();
        let mut massas = json!({});
        for n in self.asm.nodes.iter().filter(|n| !n.fixed || toca.contains(&n.id)) {
            let NodeKind::Part { path } = &n.kind else { continue };
            let f = formas.0.get(path).ok_or_else(|| falha(format!("sem o sólido de {}: insira de novo o componente", n.name)))?;
            let (m, v) = dinamica::dados_da_peca(&doc(path)?, f, toca.contains(&n.id)).map_err(|e| falha(format!("{}: {e}", n.name)))?;
            if !n.fixed {
                massas[self.nome_de(n.id)] = json!(r3(m.kg));
            }
            ce.massas.insert(n.id, m);
            ce.malhas.insert(n.id, v);
        }
        Ok((ce, massas))
    }

    /// Cópia da montagem com os motores pedidos: eles não ficam na montagem de verdade.
    pub(super) fn com_motores(&self, args: &Value) -> Result<fenkra_montagem::Assembly, ErroApi> {
        let mut a = self.asm.clone();
        for v in lista(args, "comandos")? {
            let (id, g) = self.grau_com_forca(v)?;
            let lei = valor(&v["lei"], "lei")?;
            if let Some(j) = a.joints.iter_mut().find(|j| j.id == id) {
                *(if g == Grau::Giro { &mut j.drive_angle } else { &mut j.drive_len }) = Some(lei);
            }
        }
        Ok(a)
    }

    /// Movimento com forças, ou o equilíbrio parado com `segurar`. Só lê a montagem.
    pub fn simular_mecanismo(&self, formas: &Formas, doc: impl Fn(&str) -> Result<Document, ErroApi>, args: &Value) -> Result<Value, ErroApi> {
        let (ce, massas) = self.cenario_pesado(formas, &doc, args)?;
        if let Value::Array(l) = &args["segurar"] {
            let presas = l.iter().map(|v| self.grau_com_forca(v)).collect::<Result<Vec<_>, _>>()?;
            let i = dinamica::equilibrio(&self.asm, &ce, &presas).map_err(falha)?;
            let seguram: Vec<Value> = presas
                .iter()
                .map(|(j, g)| json!({ "junta": self.nome_de(*j), "grau": nome_do_grau(*g), "esforco": r3(i.juntas.get(j).map_or(0., |e| e.comando)), "unidade": if *g == Grau::Giro { "N·m" } else { "N" } }))
                .collect();
            let mut v = self.instante(&i);
            v["status"] = json!("ok");
            v["segurar"] = json!(seguram);
            v["massa_kg"] = massas;
            return Ok(v);
        }
        let duracao = numero(args, "duracao", Some(1.), (1e-3, 60.))?;
        let quadros = numero(args, "quadros", Some(10.), (1., 200.))? as usize;
        let a = self.com_motores(args)?;
        let r = dinamica::simular(&a, &ce, duracao, quadros, |_| true).map_err(falha)?;
        let mut maximos = json!({});
        for j in &self.asm.joints {
            let Some(p) = r.picos.get(&j.id) else { continue };
            let [f, m, c, b] = p.each_ref().map(|p| json!({ "valor": r3(p.valor), "t": r3(p.t) }));
            maximos[self.nome_de(j.id)] = json!({ "forca": f, "momento": m, "comando": c, "batente": b });
        }
        let toques: Vec<Value> = ce
            .contatos
            .iter()
            .zip(&r.toques)
            .map(|(c, t)| {
                let t = t.as_ref();
                json!({ "a": self.nome_de(c.a), "b": self.nome_de(c.b), "tocou_em": t.map(|t| r3(t.tocou)), "largou_em": t.map(|t| r3(t.largou)), "forca_maxima": r3(t.map_or(0., |t| t.forca.valor)), "impulso_ns": r3(t.map_or(0., |t| t.impulso)) })
            })
            .collect();
        Ok(json!({
            "status": "ok",
            "massa_kg": massas,
            "instantes": r.instantes.iter().map(|i| self.instante(i)).collect::<Vec<_>>(),
            "maximos": maximos,
            "contatos": toques,
            "erro_das_juntas_mm": r.instantes.iter().map(|i| i.erro).fold(0., f64::max),
            "aviso": r.hiperestatico.then_some("há apoios sobrando: o movimento e a soma das reações estão certos, mas a divisão entre as juntas depende da rigidez das peças"),
        }))
    }

    /// Tensão numa peça do mecanismo: simula, leva ao cálculo tudo o que age nela no pior instante e em cada
    /// batida, e confere a reação do apoio com a do mecanismo.
    pub fn tensao_no_mecanismo(&self, formas: &Formas, doc: impl Fn(&str) -> Result<Document, ErroApi>, args: &Value) -> Result<(Value, Vec<Tensao>), ErroApi> {
        let comp = self.componente(args, "componente")?;
        let n = self.asm.node(comp).ok_or_else(|| falha("o componente não existe".into()))?;
        if n.fixed {
            return Err(ErroApi::novo("mecanismo", "a peça fixa não se move com o mecanismo: escolha uma peça móvel, ou leia as forças nela em `simular_mecanismo`"));
        }
        let NodeKind::Part { path } = &n.kind else { return Err(ErroApi::argumento("`componente` é uma peça, não um subconjunto")) };
        let d = doc(path)?;
        let forma = formas.0.get(path).ok_or_else(|| falha(format!("sem o sólido de {}: insira de novo o componente", n.name)))?;
        let nome = d.collectors.first().map_or_else(|| d.props.material.clone(), |c| fenkra_core::materiais::material_do_corpo(&d, c.id));
        let peca = tensao::peca(forma, &nome).map_err(falha)?;
        let elemento = Some(numero(args, "elemento", Some(0.), (0., 1e4))?).filter(|x| *x > 0.);
        let elementos = numero(args, "elementos", Some(8000.), (200., 200_000.))?;
        let (ce, massas) = self.cenario_pesado(formas, &doc, args)?;
        let duracao = numero(args, "duracao", Some(1.), (1e-3, 60.))?;
        let quadros = numero(args, "quadros", Some(50.), (1., 200.))? as usize;
        let r = dinamica::simular(&self.com_motores(args)?, &ce, duracao, quadros, |_| true).map_err(falha)?;
        let tensao::Casos { casos, lado, parede } = tensao::no_mecanismo(&self.asm, comp, &peca, &ce, &r, elemento, elementos).map_err(falha)?;
        let escoamento = peca.material.escoamento;
        let (mut linhas, mut guarda) = (vec![], vec![]);
        for c in casos {
            let nome = match c.origem {
                Origens::Movimento => "movimento".to_string(),
                Origens::Batida(outra) => format!("batida em {}", self.nome_de(outra)),
                Origens::FimDeCurso(j) => format!("fim de curso de {}", self.asm.joints.iter().find(|x| x.id == j).map_or("", |x| &x.name)),
            };
            let (t, x) = (c.t, c.tensao);
            let f = &x.resultado;
            let mut v = json!({
                "caso": &nome, "t": r3(t),
                "tensao_maxima_mpa": r3(f.vm_max), "onde": f.onde_vm.map(r3), "tensao_longe_do_apoio_mpa": r3(f.vm_longe),
                "deslocamento_mm": r3(f.desloc_max), "fator_de_seguranca": escoamento.map(|e| r3(f.fator(e))),
                "apoio": self.nome_de(x.apoio), "reacao_mecanismo_n": x.mecanismo.map(r3), "reacao_calculo_n": x.calculo.map(r3), "diferenca": r3(x.erro()),
                "elementos": f.elementos,
            });
            if let Some((energia, forca)) = c.pancada {
                // no fim de curso o esforço é da junta: já sai em `reacao_*`
                if !matches!(c.origem, Origens::FimDeCurso(_)) {
                    v["forca_da_batida_n"] = json!(r3(forca * x.escala));
                }
                v["energia_da_batida_j"] = json!(r3(energia));
            }
            let mut avisos = vec![];
            if f.pico_na_fixacao {
                avisos.push("a maior tensão está no apoio e cresce ao refinar: use a tensão longe do apoio");
            }
            if x.aproximado {
                avisos.push("uma das forças entrou pela face mais próxima do ponto: confira se é a face certa");
            }
            if lado > parede {
                avisos.push("o elemento é maior que a parede mais fina: a tensão serve para comparar, e a peça pode estar mais mole ou mais dura do que é");
            }
            v["avisos"] = json!(avisos);
            linhas.push(v);
            guarda.push(x);
        }
        let saida = json!({ "status": "ok", "peca": self.nome_de(comp), "material": nome, "escoamento_mpa": escoamento, "massa_kg": massas, "lado_do_elemento_mm": r3(lado), "casos": linhas, "aviso": "pré-dimensionamento: na batida as outras peças contam como rígidas, o que dá força maior que a real; quem aprova é o engenheiro" });
        Ok((saida, guarda))
    }
}
