// SPDX-License-Identifier: LGPL-2.1-or-later
//! Prendedores da montagem pela sessão (B678): criar ou trocar um conjunto de parafusos ou rebites e verificar
//! se ele aguenta. A conta é de `fenkra_montagem::prendedores` e `prendedores_conta`.

use super::mecanismo::{lista, numero, r3};
use super::{xyz, Montagem};
use crate::{r6v, ErroApi};
use fenkra_core::Id;
use fenkra_montagem::conjuntos::{self, TipoAlvo};
use fenkra_montagem::load::PartCache;
use fenkra_montagem::pilhas::{ItemPilha, Nivel};
use fenkra_montagem::prendedores::{Carga, Grupo, Pedido};
use fenkra_montagem::prendedores_conta::{analisar, Dados, Relatorio};
use fenkra_montagem::{cross, dot, norm, sub, unit, V3};
use fenkra_solidos::biblioteca::{self, TipoFixador};
use fenkra_solidos::st_verifica_solda::{Estado, AVISO};
use serde_json::{json, Value};
use std::path::Path;

pub(crate) const CRIAR: &[&str] = &["id", "nome", "familia", "tamanho", "comprimento", "superior", "inferior", "componentes", "furos", "pontos", "folga", "classe", "aperto", "atrito"];
/// Além destes, os campos do cenário de `simular_mecanismo`.
pub(crate) const VERIFICAR: &[&str] = &[
    "conjunto", "cargas", "so_carga", "classe", "aperto", "atrito", "chapas", "majoracao", "duracao", "quadros", "passo", "gravidade", "comandos", "esforcos", "forcas", "atritos", "contatos", "inicio",
];

/// Quanto o ponto dado pode ficar fora do eixo do furo, em mm.
const PERTO: f64 = 1.;

fn falha(e: String) -> ErroApi {
    ErroApi::novo("prendedor", e)
}

fn texto_opcional(args: &Value, chave: &str) -> Result<Option<String>, ErroApi> {
    match &args[chave] {
        Value::Null => Ok(None),
        Value::String(s) if !s.trim().is_empty() => Ok(Some(s.trim().to_string())),
        _ => Err(ErroApi::argumento(format!("`{chave}` é um texto"))),
    }
}

fn positivo(args: &Value, chave: &str, max: f64) -> Result<Option<f64>, ErroApi> {
    match &args[chave] {
        Value::Null => Ok(None),
        _ => numero(args, chave, None, (1e-6, max)).map(Some),
    }
}

/// Arruelas e porcas: `["iso7089", {"familia": "iso4032", "tamanho": "M8"}]`.
fn pilha(args: &Value, chave: &str) -> Result<Option<Vec<ItemPilha>>, ErroApi> {
    if args[chave].is_null() {
        return Ok(None);
    }
    let itens = lista(args, chave)?
        .iter()
        .map(|v| {
            let familia = v.as_str().or(v["familia"].as_str()).ok_or_else(|| ErroApi::argumento(format!("`{chave}` é uma lista de famílias, por exemplo [\"iso7089\", \"iso4032\"]")))?;
            let f = biblioteca::familia(familia).filter(|f| matches!(f.tipo, TipoFixador::Arruela | TipoFixador::Porca)).ok_or_else(|| ErroApi::novo("biblioteca", format!("'{familia}' não é arruela nem porca da biblioteca")))?;
            Ok(ItemPilha { familia: f.id.clone(), tamanho: v["tamanho"].as_str().map(str::to_string) })
        })
        .collect::<Result<Vec<_>, ErroApi>>()?;
    Ok(Some(itens))
}

pub(crate) fn estado_json(e: &Estado) -> (&'static str, Option<&str>) {
    match e {
        Estado::Verificada => ("verificada", None),
        Estado::Reprovada => ("reprovada", None),
        Estado::NaoVerificada(m) => ("nao_verificada", Some(m)),
    }
}

impl Montagem {
    fn grupo(&self, args: &Value) -> Result<(Id, Grupo), ErroApi> {
        let todos: Vec<(Id, Grupo)> = self.asm.conjuntos.iter().map(|c| (c.id, Grupo::Conjunto(c.id))).chain(self.asm.fileiras.iter().map(|f| (f.id, Grupo::Fileira(f.id)))).collect();
        let nomes = || todos.iter().map(|(i, _)| self.nome_de(*i)).collect::<Vec<_>>().join(", ");
        match args["conjunto"].as_str() {
            Some(n) => todos.iter().find(|(i, _)| self.ids.iter().any(|(x, y)| x == n && y == i)).copied().ok_or_else(|| ErroApi::novo("prendedor", format!("conjunto '{n}' não existe; tem: {}", nomes()))),
            None => match todos[..] {
                [um] => Ok(um),
                [] => Err(ErroApi::novo("prendedor", "a montagem não tem prendedores: use `criar_prendedores`")),
                _ => Err(ErroApi::argumento(format!("diga o `conjunto`: {}", nomes()))),
            },
        }
    }

    /// Conjunto novo, ou o de `id` com o que veio no pedido trocado: o resto fica como está.
    pub fn criar_prendedores(&mut self, raiz: &Path, args: &Value) -> Result<Value, ErroApi> {
        let mut cache = PartCache::default();
        let lib = biblioteca::publica();
        let existente = args["id"].as_str().and_then(|n| self.ids.iter().find(|(x, i)| x == n && self.asm.conjuntos.iter().any(|c| c.id == *i))).map(|x| x.1);
        if let (None, Some(n)) = (existente, args["id"].as_str()) {
            if self.ids.iter().any(|(x, _)| x == n) {
                return Err(ErroApi::argumento(format!("id '{n}' já existe na montagem")));
            }
        }
        let id = existente.unwrap_or_else(|| conjuntos::criar(&mut self.asm, "Prendedores"));
        let nome_id = args["id"].as_str().map_or_else(|| self.id_livre("p"), str::to_string);
        let mut c = self.asm.conjuntos.iter().find(|c| c.id == id).cloned().expect("conjunto achado");
        if let Some(n) = texto_opcional(args, "nome")? {
            c.nome = n;
        }
        let novo = existente.is_none();
        if let Some(f) = texto_opcional(args, "familia")? {
            let fam = biblioteca::familia(&f).filter(|f| f.tipo.e_parafuso() || f.tipo == TipoFixador::Rebite).ok_or_else(|| ErroApi::novo("biblioteca", format!("'{f}' não é parafuso nem rebite da biblioteca; consulte consultar_biblioteca")))?;
            // rebite não leva arruela nem porca
            if fam.tipo == TipoFixador::Rebite {
                (c.superior, c.inferior) = (vec![], vec![]);
            }
            c.familia = fam.id.clone();
        }
        if let Some(l) = pilha(args, "superior")? {
            c.superior = l;
        }
        if let Some(l) = pilha(args, "inferior")? {
            c.inferior = l;
        }
        if !args["comprimento"].is_null() {
            c.comprimento = if args["comprimento"] == "auto" { None } else { positivo(args, "comprimento", 1e4)? };
        }
        if !args["folga"].is_null() {
            c.folga = numero(args, "folga", None, (0., 2.))? as u8;
        }
        if let Some(x) = texto_opcional(args, "classe")? {
            c.classe = Some(x);
        }
        c.aperto = positivo(args, "aperto", 1e7)?.or(c.aperto);
        c.atrito = positivo(args, "atrito", 2.)?.or(c.atrito);

        let mut diametro = None;
        if novo || !args["furos"].is_null() || !args["pontos"].is_null() || !args["componentes"].is_null() {
            let alvos = self.alvos(raiz, &mut cache, args, id, &mut diametro)?;
            c.alvos.clear();
            c.acrescentar(&mut self.asm, alvos.into_iter().map(|t| (t, None)));
            if c.alvos.is_empty() {
                return Err(ErroApi::novo("prendedor", "nenhum furo livre nas peças: dê `pontos`, ou confira `componentes` e `furos`"));
            }
        }
        let fam = biblioteca::familia(&c.familia).ok_or_else(|| falha(format!("família desconhecida: {}", c.familia)))?;
        c.tamanho = match (texto_opcional(args, "tamanho")?, novo) {
            (Some(t), _) => fam.tamanho(&t).ok_or_else(|| ErroApi::novo("biblioteca", format!("{} não tem o tamanho {t}", fam.norma)))?.designacao.clone(),
            (None, false) => c.tamanho,
            (None, true) => diametro.and_then(|d| fam.tamanhos_para_furo(d, 0.05).first().map(|t| t.designacao.clone())).ok_or_else(|| ErroApi::argumento("diga o `tamanho`: o furo não corresponde a um da família"))?,
        };
        let (tamanho, nome) = (c.tamanho.clone(), c.nome.clone());
        if let Some(x) = self.asm.conjuntos.iter_mut().find(|x| x.id == id) {
            *x = c;
        }
        let antes: Vec<Id> = self.asm.nodes.iter().map(|n| n.id).collect();
        let r = conjuntos::sincronizar(&mut self.asm, raiz, &mut cache, lib, id);
        let erros: Vec<&str> = r.diagnosticos.iter().filter(|d| d.nivel == Nivel::Erro).map(|d| d.texto.as_str()).collect();
        if !erros.is_empty() {
            return Err(falha(erros.join("; ")));
        }
        self.ids.retain(|(_, i)| !antes.contains(i) || self.asm.node(*i).is_some());
        if novo {
            self.ids.push((nome_id.clone(), id));
        }
        for n in self.asm.nodes.iter().map(|n| n.id).filter(|n| !antes.contains(n)).collect::<Vec<_>>() {
            let x = self.id_livre("c");
            self.ids.push((x, n));
        }
        let pilhas: Vec<_> = self.asm.pilhas.iter().filter(|p| p.conjunto == Some(id)).collect();
        Ok(json!({
            "id": self.ids.iter().find(|(_, i)| *i == id).map(|x| x.0.clone()),
            "nome": nome,
            "tamanho": tamanho,
            "prendedores": pilhas.iter().map(|p| json!({ "nome": p.nome, "comprimento": p.comprimento, "componentes": p.pecas.iter().map(|x| self.nome_de(*x)).collect::<Vec<_>>() })).collect::<Vec<_>>(),
            "avisos": r.diagnosticos.iter().filter(|d| d.nivel == Nivel::Aviso).map(|d| d.texto.clone()).collect::<Vec<_>>(),
        }))
    }

    /// Furos e pontos do pedido. `diametro` recebe o do primeiro furo, para achar o tamanho.
    fn alvos(&self, raiz: &Path, cache: &mut PartCache, args: &Value, conj: Id, diametro: &mut Option<f64>) -> Result<Vec<TipoAlvo>, ErroApi> {
        let mut v = vec![];
        for p in lista(args, "pontos")? {
            let comp = self.componente(p, "componente")?;
            let pl = self.asm.lugar(comp).unwrap_or_default();
            let u = xyz(&p["sentido"], "sentido")?;
            if norm(u) < 1e-9 {
                return Err(ErroApi::argumento("`sentido` é o vetor da cabeça para dentro do material"));
            }
            v.push(TipoAlvo::Ponto { comp, pos: pl.to_local(xyz(&p["ponto"], "ponto")?), dir: unit(pl.dir_to_local(u)) });
        }
        if !v.is_empty() && args["furos"].is_null() {
            return Ok(v);
        }
        let mut a = self.asm.clone();
        if !args["componentes"].is_null() {
            let so = lista(args, "componentes")?.iter().map(|x| self.componente(&json!({ "c": x }), "c")).collect::<Result<Vec<_>, _>>()?;
            a.nodes.retain(|n| so.contains(&n.id));
        }
        // o furo que já tem prendedor de outro conjunto não ganha um segundo
        let ocupados: Vec<(V3, V3)> = self.asm.pilhas.iter().filter(|p| p.conjunto != Some(conj)).filter_map(|p| self.asm.lugar(p.ancora.comp).map(|pl| (pl.point(p.ancora.pos), unit(pl.dir(p.ancora.dir))))).collect();
        let fora = |p: V3, q: V3, u: V3| {
            let d = sub(p, q);
            norm(sub(d, u.map(|x| x * dot(d, u))))
        };
        let livres: Vec<_> = conjuntos::disponiveis(&a, raiz, cache)
            .into_iter()
            .filter(|f| f.diametro.is_some())
            .filter(|f| !ocupados.iter().any(|(q, u)| norm(cross(*u, f.sentido)) < 1e-3 && fora(f.mundo, *q, *u) < 0.1))
            .collect();
        let escolhidos: Vec<_> = if args["furos"].is_null() {
            livres
        } else {
            lista(args, "furos")?
                .iter()
                .map(|p| {
                    let p = xyz(p, "furos")?;
                    livres.iter().find(|f| fora(p, f.mundo, unit(f.sentido)) < PERTO).cloned().ok_or_else(|| ErroApi::novo("prendedor", format!("nenhum furo livre passa por {:?}", r6v(p))))
                })
                .collect::<Result<_, _>>()?
        };
        *diametro = escolhidos.first().and_then(|f| f.diametro);
        v.extend(escolhidos.into_iter().map(|f| f.tipo));
        Ok(v)
    }

    /// Força em cada prendedor e se ele aguenta. Só lê a montagem.
    pub fn verificar_prendedores(&self, raiz: &Path, args: &Value) -> Result<Value, ErroApi> {
        let (id, grupo) = self.grupo(args)?;
        let mut dados = Dados { classe: texto_opcional(args, "classe")?, aperto: positivo(args, "aperto", 1e7)?, atrito: positivo(args, "atrito", 2.)?, majoracao: positivo(args, "majoracao", 10.)?.unwrap_or(0.), ..Default::default() };
        if let Some(o) = args["chapas"].as_object() {
            for (k, v) in o {
                let c = self.componente(&json!({ "c": k }), "c")?;
                if let Some(m) = texto_opcional(v, "material")? {
                    dados.materiais.insert(c, m);
                }
                if let Some(x) = positivo(v, "fu", 3000.)? {
                    dados.fu.insert(c, x);
                }
            }
        } else if !args["chapas"].is_null() {
            return Err(ErroApi::argumento("`chapas` é um objeto, por exemplo {\"c1\": {\"material\": \"ASTM A36\"}}"));
        }
        let mut cargas = vec![];
        for v in lista(args, "cargas")? {
            let forca = if v["forca"].is_null() { [0.; 3] } else { xyz(&v["forca"], "forca")? };
            let momento = if v["momento"].is_null() { [0.; 3] } else { xyz(&v["momento"], "momento")? };
            if norm(forca) + norm(momento) == 0. {
                return Err(ErroApi::argumento("cada carga precisa de `forca` (N) ou `momento` (N·m), [x, y, z] no mundo"));
            }
            cargas.push(Carga { comp: self.componente(v, "componente")?, ponto: xyz(&v["ponto"], "ponto")?, forca, momento });
        }
        let so_carga = args["so_carga"].as_bool().unwrap_or(false);
        if so_carga && cargas.is_empty() {
            return Err(ErroApi::argumento("`so_carga` precisa de `cargas`"));
        }
        let mexe = ["duracao", "comandos", "contatos", "inicio"].iter().any(|k| !args[*k].is_null());
        let movimento = if mexe && !so_carga { Some((numero(args, "duracao", Some(1.), (1e-3, 60.))?, numero(args, "quadros", Some(50.), (1., 200.))? as usize)) } else { None };
        let pedido = Pedido { cargas, so_carga, cenario: self.cenario(args)?, movimento };
        let a = self.com_motores(args)?;
        let r = analisar(&a, raiz, &mut PartCache::default(), biblioteca::publica(), grupo, &pedido, &dados).map_err(falha)?;
        Ok(self.relatorio_prendedores(id, &r))
    }

    fn relatorio_prendedores(&self, id: Id, r: &Relatorio) -> Value {
        let (estado, motivo) = estado_json(r.estado());
        let por_cento = |k: Option<f64>| k.map(|k| r3(k));
        let linhas: Vec<Value> = r
            .prendedores
            .iter()
            .map(|p| {
                let (e, m) = estado_json(&p.estado);
                json!({
                    "nome": p.nome, "posicao": r6v(p.p).map(r3), "norma": p.norma, "tamanho": p.tamanho, "classe": p.classe,
                    "estado": e, "motivo": m, "aproveitamento": por_cento(p.aproveitamento), "manda": p.manda, "caso": p.caso,
                    "corte_n": r3(p.corte), "tracao_n": r3(p.tracao), "contas": p.contas,
                })
            })
            .collect();
        // do movimento, só o quadro em que a união passa mais força
        let peso = |i: usize| r.forcas.casos[i].esforcos.iter().map(|(f, m)| norm(*f) + norm(*m) / 100.).sum::<f64>();
        let movimento = (0..r.forcas.casos.len()).filter(|i| r.forcas.casos[*i].nome == "movimento").max_by(|a, b| peso(*a).total_cmp(&peso(*b)));
        let casos: Vec<Value> = (0..r.forcas.casos.len())
            .filter(|i| r.forcas.casos[*i].nome != "movimento" || movimento == Some(*i))
            .map(|i| {
                let c = &r.forcas.casos[i];
                let em: Vec<Value> = r.forcas.corpos[1..].iter().zip(&c.esforcos).map(|(k, (f, m))| json!({ "pecas": k.comps.iter().map(|x| self.nome_de(*x)).collect::<Vec<_>>(), "forca_n": f.map(r3), "momento_nm": m.map(|x| r3(x * 1e-3)), "centro": k.g.map(r3) })).collect();
                json!({ "caso": c.nome, "t": r3(c.t), "no_conjunto": em })
            })
            .collect();
        json!({
            "status": "ok",
            "conjunto": self.nome_de(id),
            "estado": estado,
            "motivo": motivo,
            "aproveitamento": por_cento(r.aproveitamento()),
            "apoio": r.forcas.corpos.first().map(|k| k.comps.iter().map(|x| self.nome_de(*x)).collect::<Vec<_>>()),
            "majoracao": r.majoracao,
            "casos": casos,
            "prendedores": linhas,
            "sugestao": r.sugestao.as_ref().map(|s| json!({ "tamanho": s.tamanho, "aproveitamento": r3(s.aproveitamento), "atual": s.atual, "furo_mm": r3(s.furo) })),
            "sem_sugestao": r.sem_sugestao,
            "avisos": r.avisos,
            "aviso": AVISO,
        })
    }
}
