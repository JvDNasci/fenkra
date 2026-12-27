// SPDX-License-Identifier: LGPL-2.1-or-later
//! Juntas, limites, acoplamentos e conferência de interferência da montagem pela sessão (B420).
//!
//! A conta é a do aplicativo (`fenkra_montagem::kin` e `interferencia`): aqui só se lê o pedido e se diz
//! o que aconteceu. Quem pede um valor além do limite recebe o valor alcançado, nunca o pedido.

use super::{relatorio_solucao, valor, Formas, Montagem};
use crate::{r6, r6v, ErroApi};
use fenkra_core::{expr, Id};
use fenkra_montagem::interferencia::{analisar, Achado, OpcoesInterf};
use fenkra_montagem::kin::{aceita_levar, levar_a, medir_grau, no_batente, CouplingKind, Faixa, Grau, JFrame, JRef, Joint, JointKind, Limite};
use fenkra_montagem::load::PartCache;
use fenkra_montagem::proposta::sistema;
use fenkra_montagem::solve::solve;
use fenkra_montagem::{Geom, NodeKind, Placement};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

/// Passo máximo ao levar uma junta: o solucionador segue melhor um caminho curto do que um salto.
const PASSO_GRAUS: f64 = 15.;
const PASSO_MM: f64 = 50.;
/// Diferença, em graus ou mm, abaixo da qual a junta chegou ao valor pedido.
const TOL_CHEGOU: f64 = 1e-3;
/// Posições de uma varredura de interferência: cada uma é uma análise inteira.
const POSICOES_MAX: usize = 200;

pub(super) const GRAUS: [(&str, Grau); 6] = [("giro", Grau::Giro), ("curso", Grau::Curso), ("curso_x", Grau::CursoX), ("curso_y", Grau::CursoY), ("inclinacao", Grau::Inclinacao), ("trajeto", Grau::Trajeto)];

pub(super) fn nome_do_grau(g: Grau) -> &'static str {
    GRAUS.iter().find(|(_, x)| *x == g).map_or("giro", |(n, _)| n)
}

fn nome_do_tipo(k: &JointKind) -> &'static str {
    match k {
        JointKind::Revolute => "revolucao",
        JointKind::Prismatic => "prismatica",
        JointKind::Cylindrical => "cilindrica",
        JointKind::Screw { .. } => "parafuso",
        JointKind::Spherical => "esferica",
        JointKind::Planar => "planar",
        JointKind::Rigid => "rigida",
        JointKind::PointCurve { .. } => "ponto_em_curva",
        JointKind::Cam { .. } => "came",
    }
}

fn graus_da_junta(j: &Joint) -> String {
    let l: Vec<&str> = j.kind.graus().iter().map(|g| nome_do_grau(*g)).collect();
    if l.is_empty() { "nenhum".into() } else { l.join(", ") }
}

/// Extremo de uma faixa: `null` deixa aberto.
fn extremo(v: &Value, chave: &str) -> Result<Limite, ErroApi> {
    match v {
        Value::Null => Ok(Limite::default()),
        v => v.as_f64().filter(|x| x.is_finite()).map(|valor| Limite { ligado: true, valor }).ok_or_else(|| ErroApi::argumento(format!("limite de `{chave}`: use [mínimo, máximo] em números (graus ou mm); null deixa o extremo aberto"))),
    }
}

/// `{"giro": [-90, 0], "curso": [0, null]}` na junta. `null` no lugar da faixa tira o limite.
fn por_limites(j: &mut Joint, v: &Value) -> Result<(), ErroApi> {
    let o = v.as_object().filter(|o| !o.is_empty()).ok_or_else(|| ErroApi::argumento("`limites` é um objeto, por exemplo {\"giro\": [-90, 0]}"))?;
    for (k, faixa) in o {
        let g = GRAUS.iter().find(|(n, g)| n == k && j.kind.graus().contains(g)).map(|(_, g)| *g).ok_or_else(|| ErroApi::argumento(format!("a junta {} não tem o grau '{k}'; tem: {}", nome_do_tipo(&j.kind), graus_da_junta(j))))?;
        let nova = match faixa {
            Value::Null => Faixa::default(),
            Value::Array(l) if l.len() == 2 => Faixa { min: extremo(&l[0], k)?, max: extremo(&l[1], k)? },
            _ => return Err(ErroApi::argumento(format!("limite de `{k}`: use [mínimo, máximo]"))),
        };
        if nova.min.ligado && nova.max.ligado && nova.min.valor > nova.max.valor {
            return Err(ErroApi::argumento(format!("limite de `{k}`: o mínimo ({}) é maior que o máximo ({})", nova.min.valor, nova.max.valor)));
        }
        *j.limites.faixa_mut(g) = nova;
    }
    Ok(())
}

fn limites_json(j: &Joint) -> Value {
    let mut o = json!({});
    for g in j.kind.graus() {
        let f = j.limites.faixa(*g);
        if f.ligada() {
            let e = |l: &Limite| if l.ligado { json!(r6(l.valor)) } else { Value::Null };
            o[nome_do_grau(*g)] = json!([e(&f.min), e(&f.max)]);
        }
    }
    o
}

/// Diferença entre dois valores do grau; no giro, −180° e 180° são a mesma posição.
fn falta(g: Grau, alvo: f64, valor: f64) -> f64 {
    let d = alvo - valor;
    if g == Grau::Giro { (d + 180.).rem_euclid(360.) - 180. } else { d }
}

impl Montagem {
    pub(super) fn junta(&self, args: &Value, chave: &str) -> Result<Id, ErroApi> {
        let nome = args[chave].as_str().ok_or_else(|| ErroApi::argumento(format!("falta `{chave}` (id da junta)")))?;
        self.ids
            .iter()
            .find(|(n, id)| n == nome && self.asm.joints.iter().any(|j| j.id == *id))
            .map(|(_, id)| *id)
            .ok_or_else(|| ErroApi::novo("junta", format!("junta '{nome}' não existe; veja `montagem`")))
    }

    fn dados_da_junta(&self, id: Id) -> Result<&Joint, ErroApi> {
        self.asm.joints.iter().find(|j| j.id == id).ok_or_else(|| ErroApi::novo("junta", "a junta não existe mais"))
    }

    fn lugares(&self) -> HashMap<Id, Placement> {
        self.asm.nodes.iter().map(|n| (n.id, n.placement)).collect()
    }

    fn medida(&self, j: &Joint, g: Grau) -> Option<f64> {
        Some(medir_grau(j, g, &self.asm.lugar(j.a.comp)?, &self.asm.lugar(j.b.comp)?))
    }

    fn novo_id(&self, args: &Value, base: &str) -> Result<String, ErroApi> {
        match args["id"].as_str() {
            Some(i) if self.ids.iter().any(|(n, _)| n == i) => Err(ErroApi::argumento(format!("id '{i}' já existe na montagem"))),
            Some(i) => Ok(i.to_string()),
            None => Ok(self.id_livre(base)),
        }
    }

    /// Junta como o agente a lê: tipo, componentes, valor de cada grau, limites e batente.
    fn junta_json(&self, j: &Joint, pl: &HashMap<Id, Placement>) -> Value {
        let mut valores = json!({});
        for g in j.kind.graus() {
            valores[nome_do_grau(*g)] = json!(self.medida(j, *g).map(r6));
        }
        json!({
            "id": self.nome_de(j.id), "nome": j.name, "tipo": nome_do_tipo(&j.kind), "a": self.nome_de(j.a.comp), "b": self.nome_de(j.b.comp),
            "valores": valores, "limites": limites_json(j), "no_batente": no_batente(j, pl), "suprimida": j.suppressed,
        })
    }

    /// Juntas e acoplamentos, para `montagem`.
    pub(super) fn juntas_json(&self) -> (Vec<Value>, Vec<Value>) {
        let pl = self.lugares();
        let juntas = self.asm.joints.iter().map(|j| self.junta_json(j, &pl)).collect();
        let acoplamentos = self
            .asm
            .couplings
            .iter()
            .map(|c| {
                let tipo = match c.kind {
                    CouplingKind::Gear => "engrenagem",
                    CouplingKind::RackPinion => "pinhao_cremalheira",
                    CouplingKind::Cable => "cabo",
                };
                json!({ "id": self.nome_de(c.id), "tipo": tipo, "a": self.nome_de(c.a), "b": self.nome_de(c.b), "razao": c.ratio })
            })
            .collect();
        (juntas, acoplamentos)
    }

    pub fn criar_junta(&mut self, formas: &Formas, args: &Value) -> Result<Value, ErroApi> {
        let tipo = args["tipo"].as_str().ok_or_else(|| ErroApi::argumento("falta `tipo` da junta"))?;
        let kind = match tipo {
            "revolucao" => JointKind::Revolute,
            "prismatica" => JointKind::Prismatic,
            "cilindrica" => JointKind::Cylindrical,
            "parafuso" => {
                let pitch = valor(&args["passo"], "passo")?;
                let v = expr::eval_str(&pitch, &self.asm.vars()).map_err(|e| ErroApi::argumento(format!("`passo`: {e}")))?;
                if v == 0. {
                    return Err(ErroApi::argumento("`passo` é o avanço por volta em mm e não pode ser zero"));
                }
                JointKind::Screw { pitch }
            }
            "esferica" => JointKind::Spherical,
            "planar" => JointKind::Planar,
            "rigida" => JointKind::Rigid,
            t => return Err(ErroApi::argumento(format!("junta '{t}' não existe; use revolucao, prismatica, cilindrica, parafuso, esferica, planar ou rigida"))),
        };
        let id_agente = self.novo_id(args, "j")?;
        let a = self.elemento(formas, &args["a"], "a")?;
        let como_esta = matches!(kind, JointKind::Prismatic | JointKind::Rigid);
        if !matches!(kind, JointKind::Spherical | JointKind::Rigid) && matches!(a.geom, Geom::Point(_)) {
            return Err(ErroApi::argumento(format!("a junta {tipo} precisa de uma direção em `a`: use face, eixo ou plano, e não ponto")));
        }
        let fa = sistema(&a.geom);
        let (comp_b, fb, fontes) = if como_esta {
            // prende na posição de agora: o sistema de `b` é o de `a`, visto da outra peça
            let b = self.componente(&args["b"], "componente")?;
            let (pa, pb) = (self.asm.lugar(a.comp).unwrap_or_default(), self.asm.lugar(b).unwrap_or_default());
            let (o, z, x) = fa.world(&pa);
            (b, JFrame { o: pb.to_local(o), z: pb.dir_to_local(z), x: pb.dir_to_local(x) }, [None, None])
        } else {
            let b = self.elemento(formas, &args["b"], "b")?;
            if !matches!(kind, JointKind::Spherical) && matches!(b.geom, Geom::Point(_)) {
                return Err(ErroApi::argumento(format!("a junta {tipo} precisa de uma direção em `b`: use face, eixo ou plano, e não ponto")));
            }
            (b.comp, sistema(&b.geom), [Some(a), Some(b)])
        };
        if a.comp == comp_b {
            return Err(ErroApi::argumento("os dois lados da junta são do mesmo componente"));
        }
        let id = self.asm.add_joint(kind, JRef { comp: a.comp, frame: fa }, JRef { comp: comp_b, frame: fb });
        self.ids.push((id_agente.clone(), id));
        if let Some(j) = self.asm.joints.iter_mut().find(|j| j.id == id) {
            j.fontes = fontes;
            if let Some(n) = args["nome"].as_str() {
                j.name = n.to_string();
            }
            if !args["limites"].is_null() {
                por_limites(j, &args["limites"])?;
            }
        }
        self.resolver_junta(id, "a junta não fecha com as restrições e as peças fixas de agora: solte um dos componentes ou tire a restrição em conflito")
    }

    /// Resolve e devolve a junta; se ela não fecha, é erro, e quem chamou volta ao estado de antes.
    fn resolver_junta(&mut self, id: Id, motivo: &str) -> Result<Value, ErroApi> {
        let r = solve(&mut self.asm);
        if !r.converged || r.failed.contains(&id) {
            let falhas: Vec<String> = r.failed.iter().map(|i| self.nome_de(*i)).collect();
            return Err(ErroApi::novo("junta", format!("{motivo} (não fecharam: {})", if falhas.is_empty() { "nenhuma isolada".into() } else { falhas.join(", ") })));
        }
        let mut saida = self.junta_json(self.dados_da_junta(id)?, &self.lugares());
        saida["solucao"] = relatorio_solucao(self, &r);
        saida["status"] = json!("ok");
        Ok(saida)
    }

    pub fn limitar_junta(&mut self, args: &Value) -> Result<Value, ErroApi> {
        let id = self.junta(args, "junta")?;
        if let Some(j) = self.asm.joints.iter_mut().find(|j| j.id == id) {
            por_limites(j, &args["limites"])?;
        }
        self.resolver_junta(id, "a montagem não fecha dentro desse limite")
    }

    fn grau_pedido(&self, id: Id, args: &Value) -> Result<Grau, ErroApi> {
        let j = self.dados_da_junta(id)?;
        let g = match args["grau"].as_str() {
            None => j.kind.graus().iter().copied().find(|g| aceita_levar(j, *g)),
            Some(n) => GRAUS.iter().find(|(x, g)| *x == n && j.kind.graus().contains(g)).map(|(_, g)| *g),
        };
        g.filter(|g| aceita_levar(j, *g)).ok_or_else(|| ErroApi::novo("junta", format!("a junta {} não recebe esse movimento; graus que ela tem: {}", nome_do_tipo(&j.kind), graus_da_junta(j))))
    }

    /// Leva a junta por passos curtos. Devolve o valor alcançado e se a montagem fechou.
    fn levar(&mut self, id: Id, g: Grau, alvo: f64) -> Result<(f64, bool), ErroApi> {
        let inicio = self.medida(self.dados_da_junta(id)?, g).unwrap_or(0.);
        let passo = if g.angular() { PASSO_GRAUS } else { PASSO_MM };
        let n = ((alvo - inicio).abs() / passo).ceil().clamp(1., 400.) as usize;
        let mut fechou = true;
        for k in 1..=n {
            let v = if k == n { alvo } else { inicio + (alvo - inicio) * k as f64 / n as f64 };
            fechou = levar_a(&mut self.asm, id, g, v).converged;
        }
        Ok((self.medida(self.dados_da_junta(id)?, g).unwrap_or(0.), fechou))
    }

    pub fn mover_junta(&mut self, args: &Value) -> Result<Value, ErroApi> {
        let id = self.junta(args, "junta")?;
        let g = self.grau_pedido(id, args)?;
        let texto = valor(&args["valor"], "valor")?;
        let alvo = expr::eval_str(&texto, &self.asm.vars()).map_err(|e| ErroApi::argumento(format!("`valor`: {e}")))?;
        self.levar(id, g, alvo)?;
        // sem o comando, a montagem tem de fechar sozinha onde parou: é essa posição que se mede
        let r = solve(&mut self.asm);
        if !r.converged {
            return Err(ErroApi::novo("junta", format!("a montagem não fecha com {} em {alvo}; nada mudou", nome_do_grau(g))));
        }
        let j = self.dados_da_junta(id)?;
        let chegou_em = self.medida(j, g).unwrap_or(0.);
        let batente = no_batente(j, &self.lugares());
        let chegou = falta(g, alvo, chegou_em).abs() <= TOL_CHEGOU;
        let mut saida = self.junta_json(self.dados_da_junta(id)?, &self.lugares());
        saida["pedido"] = json!(r6(alvo));
        saida["alcancado"] = json!(r6(chegou_em));
        saida["status"] = json!(if chegou { "ok" } else { "aviso" });
        if !chegou {
            saida["mensagem"] = json!(if batente { "parou no limite da junta" } else { "as restrições e as outras juntas não deixam chegar ao valor pedido" });
        }
        saida["solucao"] = relatorio_solucao(self, &r);
        Ok(saida)
    }

    pub fn acoplar(&mut self, args: &Value) -> Result<Value, ErroApi> {
        let tipo = args["tipo"].as_str().ok_or_else(|| ErroApi::argumento("falta `tipo` do acoplamento"))?;
        let (kind, ga, gb) = match tipo {
            "engrenagem" => (CouplingKind::Gear, Grau::Giro, Grau::Giro),
            "pinhao_cremalheira" => (CouplingKind::RackPinion, Grau::Giro, Grau::Curso),
            "cabo" => (CouplingKind::Cable, Grau::Curso, Grau::Curso),
            t => return Err(ErroApi::argumento(format!("acoplamento '{t}' não existe; use engrenagem, pinhao_cremalheira ou cabo"))),
        };
        let (a, b) = (self.junta(args, "a")?, self.junta(args, "b")?);
        if a == b {
            return Err(ErroApi::argumento("`a` e `b` são a mesma junta"));
        }
        for (id, g, lado) in [(a, ga, "a"), (b, gb, "b")] {
            let j = self.dados_da_junta(id)?;
            if !j.kind.graus().contains(&g) {
                return Err(ErroApi::novo("junta", format!("{tipo}: a junta `{lado}` precisa ter {}, e a {} tem {}", nome_do_grau(g), nome_do_tipo(&j.kind), graus_da_junta(j))));
            }
        }
        let razao = valor(&args["razao"], "razao")?;
        let k = expr::eval_str(&razao, &self.asm.vars()).map_err(|e| ErroApi::argumento(format!("`razao`: {e}")))?;
        if k == 0. {
            return Err(ErroApi::argumento("`razao` não pode ser zero: engrenagem usa −z1/z2, pinhão usa mm por volta, cabo usa curso de b por curso de a"));
        }
        let id_agente = self.novo_id(args, "a")?;
        let id = self.asm.add_coupling(kind, a, b, &razao);
        self.ids.push((id_agente.clone(), id));
        let r = solve(&mut self.asm);
        if !r.converged {
            return Err(ErroApi::novo("junta", "o acoplamento não fecha com as juntas de agora: confira a razão e os limites das duas"));
        }
        Ok(json!({ "id": id_agente, "tipo": tipo, "razao": r6(k), "status": "ok", "solucao": relatorio_solucao(self, &r) }))
    }

    pub fn colorir(&mut self, args: &Value, cor: Option<[u8; 3]>) -> Result<Value, ErroApi> {
        let comp = self.componente(args, "componente")?;
        let nome = self.nome_de(comp);
        if let Some(n) = self.asm.node_mut(comp) {
            n.color = cor;
        }
        Ok(json!({ "componente": nome, "cor": cor }))
    }

    // ------------------------------------------------------------------ interferência

    fn achados_json(&self, achados: &[Achado]) -> Vec<Value> {
        achados
            .iter()
            .map(|x| {
                let mut v = json!({ "a": self.nome_de(x.a.comp), "b": self.nome_de(x.b.comp), "tipo": if x.coincidente() { "contato" } else { "interferencia" }, "volume": r6(x.volume) });
                if let Some((l, h)) = x.caixa {
                    v["caixa"] = json!({ "min": r6v(l), "max": r6v(h) });
                }
                v
            })
            .collect()
    }

    /// Volume comum entre as peças, na posição de agora ou ao longo do movimento de uma junta. Só lê: a
    /// varredura anda numa cópia.
    pub fn conferir_interferencia(&self, raiz: &Path, formas: &Formas, args: &Value) -> Result<Value, ErroApi> {
        let mut op = OpcoesInterf { coincidencia: args["contato"].as_bool().unwrap_or(false), ..Default::default() };
        if !args["tolerancia"].is_null() {
            op.tol = args["tolerancia"].as_f64().filter(|t| *t >= 0. && t.is_finite()).ok_or_else(|| ErroApi::argumento("`tolerancia` é o volume comum mínimo em mm³, zero ou mais"))?;
        }
        let pecas = self.asm.nodes.iter().filter(|n| matches!(n.kind, NodeKind::Part { .. })).count();
        if pecas < 2 {
            return Err(ErroApi::novo("componente", "a interferência compara duas peças ou mais: use inserir_componente"));
        }
        // peça que não abre sairia da conta calada, e o resultado diria "livre"
        let sem_forma: Vec<&str> = self.asm.nodes.iter().filter_map(|n| if let NodeKind::Part { path } = &n.kind { (!formas.0.contains_key(path)).then_some(n.name.as_str()) } else { None }).collect();
        if !sem_forma.is_empty() {
            return Err(ErroApi::novo("componente", format!("sem o sólido de {}: insira de novo o componente", sem_forma.join(", "))));
        }
        let mut cache = PartCache::default();
        let v = &args["varrer"];
        if v.is_null() {
            let achados = analisar(&self.asm, Some(raiz), &mut cache, &op);
            let livre = !achados.iter().any(|x| !x.coincidente());
            return Ok(json!({ "livre": livre, "tolerancia": op.tol, "pares": self.achados_json(&achados) }));
        }
        let mut copia = self.clone();
        let id = copia.junta(v, "junta")?;
        let g = copia.grau_pedido(id, v)?;
        let numero = |k: &str| v[k].as_f64().filter(|x| x.is_finite()).ok_or_else(|| ErroApi::argumento(format!("`varrer.{k}` é um número em graus ou mm")));
        let (de, ate) = (numero("de")?, numero("ate")?);
        let posicoes = match &v["posicoes"] {
            Value::Null => 10,
            x => x.as_u64().map(|n| n as usize).filter(|n| (2..=POSICOES_MAX).contains(n)).ok_or_else(|| ErroApi::argumento(format!("`varrer.posicoes` vai de 2 a {POSICOES_MAX}")))?,
        };
        let mut linhas = vec![];
        let mut primeira = Value::Null;
        for k in 0..posicoes {
            let alvo = de + (ate - de) * k as f64 / (posicoes - 1) as f64;
            let (valor, fechou) = copia.levar(id, g, alvo)?;
            let achados = analisar(&copia.asm, Some(raiz), &mut cache, &op);
            let livre = !achados.iter().any(|x| !x.coincidente());
            if !livre && primeira.is_null() {
                primeira = json!(r6(valor));
            }
            let chegou = fechou && falta(g, alvo, valor).abs() <= TOL_CHEGOU;
            linhas.push(json!({ "pedido": r6(alvo), "valor": r6(valor), "alcancou": chegou, "livre": livre, "pares": copia.achados_json(&achados) }));
        }
        Ok(json!({ "livre": primeira.is_null(), "primeira_interferencia_em": primeira, "grau": nome_do_grau(g), "tolerancia": op.tol, "posicoes": linhas }))
    }

    /// Lê os componentes de uma montagem gravada: os nomes viram ids para o agente.
    pub(crate) fn de_arquivo(asm: fenkra_montagem::Assembly) -> Montagem {
        let mut m = Montagem { asm, ids: vec![] };
        let prendedores: Vec<Id> = m.asm.conjuntos.iter().map(|x| x.id).chain(m.asm.fileiras.iter().map(|x| x.id)).collect();
        let (comps, restricoes, juntas, acoplamentos): (Vec<Id>, Vec<Id>, Vec<Id>, Vec<Id>) = (
            m.asm.nodes.iter().map(|n| n.id).collect(),
            m.asm.mates.iter().map(|x| x.id).collect(),
            m.asm.joints.iter().map(|x| x.id).collect(),
            m.asm.couplings.iter().map(|x| x.id).collect(),
        );
        for (base, lista) in [("c", comps), ("r", restricoes), ("j", juntas), ("a", acoplamentos), ("p", prendedores)] {
            for id in lista {
                let n = m.id_livre(base);
                m.ids.push((n, id));
            }
        }
        m
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_volta_mais_curta_vale_no_giro() {
        assert!(falta(Grau::Giro, 180., -180.).abs() < 1e-9);
        assert!((falta(Grau::Giro, 90., 0.) - 90.).abs() < 1e-9);
        assert!((falta(Grau::Curso, 360., 0.) - 360.).abs() < 1e-9);
    }

    #[test]
    fn todo_grau_tem_nome() {
        for g in [Grau::Giro, Grau::Curso, Grau::CursoX, Grau::CursoY, Grau::Inclinacao, Grau::Trajeto] {
            assert!(GRAUS.iter().any(|(_, x)| *x == g), "{}", g.label());
        }
    }
}
