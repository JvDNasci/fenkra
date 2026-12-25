// SPDX-License-Identifier: LGPL-2.1-or-later
//! Oficina do avião agrícola: executa o roteiro em JSON que `aviao.py` escreve, pelas mesmas APIs que
//! o aplicativo usa. Existe porque o MCP e a linha de comando ainda não têm multi-seções, aparência,
//! vínculo com peça mestre nem juntas.
//!
//! oficina pecas PASTA ROTEIRO.json          cria as peças e diz o estado de cada comando
//! oficina montar PASTA ROTEIRO.json         cria a montagem com restrições, juntas e posições
//! oficina conferir PASTA A.fka              estado, validade, liberdade, interferências nos extremos
//! oficina mudar PASTA A.fka NOME=EXPR...    muda o mestre, atualiza os vínculos e resolve
//! oficina foto PASTA A.fka SAIDA LISTA.json imagens da montagem

use fenkra_core::sketch::{Curve, Kind};
use fenkra_core::*;
use fenkra_montagem::interferencia::{analisar, Escopo, OpcoesInterf};
use fenkra_montagem::kin::{levar_a, CouplingKind, Faixa, Grau, JFrame, JRef, JointKind};
use fenkra_montagem::load::{full_path, geom_at, refresh_refs, PartCache};
use fenkra_montagem::releitura::viva_da_face;
use fenkra_montagem::solve::{dof_per_comp, solve};
use fenkra_montagem::parametros;
use fenkra_montagem::*;
use fenkra_solidos::{recompute, Status};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

type R<T> = Result<T, String>;
type Vars = HashMap<String, f64>;

fn txt(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn num(v: &Value, vars: &Vars) -> R<f64> {
    fenkra_core::expr::eval_str(&txt(v), vars).map_err(|e| format!("'{}': {e}", txt(v)))
}

fn ponto(v: &Value, vars: &Vars) -> R<V3> {
    Ok([num(&v[0], vars)?, num(&v[1], vars)?, num(&v[2], vars)?])
}

/// Troca cada texto `@nome` pelo id daquele item.
fn ids(v: &Value, m: &HashMap<String, Id>) -> R<Value> {
    Ok(match v {
        Value::String(s) if s.starts_with('@') => json!(m.get(&s[1..]).ok_or_else(|| format!("item '{s}' não existe"))?.0),
        Value::Array(l) => Value::Array(l.iter().map(|x| ids(x, m)).collect::<R<_>>()?),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| Ok((k.clone(), ids(x, m)?))).collect::<R<_>>()?),
        _ => v.clone(),
    })
}

fn de<T: serde::de::DeserializeOwned>(v: &Value, m: &HashMap<String, Id>) -> R<T> {
    let w = ids(v, m)?;
    serde_json::from_value(w.clone()).map_err(|e| format!("{e} em {w}"))
}

// ------------------------------------------------------------------------------- peças

/// Esboço em que cada ponto tem duas cotas até a origem, com fórmula: fica totalmente restrito e segue
/// os parâmetros.
fn esboco(d: &mut Document, i: &Value, m: &HashMap<String, Id>, vars: &Vars) -> R<Id> {
    let mut s = SketchData::default();
    let mut nomes: HashMap<String, Id> = HashMap::new();
    let mut al = || d.alloc();
    let o = s.add_point(&mut al, 0., 0.);
    if let Some(p) = s.points.last_mut() {
        p.fixed = true;
    }
    nomes.insert("O".into(), o);
    for p in i["pts"].as_array().into_iter().flatten() {
        let v = [num(&p[1], vars)?, num(&p[2], vars)?];
        let id = s.add_point(&mut al, v[0], v[1]);
        nomes.insert(txt(&p[0]), id);
        for (k, x) in v.iter().enumerate() {
            let kind = match (x.abs() < 1e-9, k) {
                (true, 0) => Kind::VerticalPts(o, id),
                (true, _) => Kind::HorizontalPts(o, id),
                (false, 0) => Kind::DistanceX(o, id, txt(&p[1])),
                (false, _) => Kind::DistanceY(o, id, txt(&p[2])),
            };
            s.add_constraint(&mut al, kind);
            // a geometria já nasce do lado certo: cota negativa entra como virada
            if let Some(c) = s.constraints.last_mut() {
                c.flipped = *x < -1e-9;
            }
        }
    }
    let pt = |v: &Value| nomes.get(&txt(v)).copied().ok_or_else(|| format!("ponto {v} não existe"));
    for c in i["curvas"].as_array().into_iter().flatten() {
        let g = match c[0].as_str().unwrap_or("") {
            "l" => Curve::Line { a: pt(&c[1])?, b: pt(&c[2])? },
            "a" => Curve::Arc { c: pt(&c[1])?, s: pt(&c[2])?, e: pt(&c[3])? },
            "c" => Curve::Circle { c: pt(&c[1])?, r: num(&c[2], vars)? },
            "p" => Curve::Point { p: pt(&c[1])? },
            "s" => Curve::Spline { pts: c[1].as_array().into_iter().flatten().map(&pt).collect::<R<_>>()? },
            x => return Err(format!("curva '{x}'")),
        };
        let circulo = matches!(g, Curve::Circle { .. });
        let id = s.add_curve(&mut al, g, false);
        if circulo {
            s.add_constraint(&mut al, Kind::Radius(id, txt(&c[2])));
        }
    }
    let plane: PlaneRef = de(&i["plano"], m)?;
    Ok(d.add_feature(FeatureKind::Sketch(Sketch { plane, data: s })))
}

fn criar_peca(e: &Value, mestre: &Option<(String, Vec<(String, LinkedGeo)>)>) -> R<Document> {
    let mut d = Document::new(&txt(&e["nome"]));
    d.props.description = txt(&e["nome"]);
    d.props.pn = txt(&e["pn"]);
    if let Some(x) = e["material"].as_str() {
        d.props.material = x.into();
    }
    d.origin_visible = false;
    if let Some((arq, pubs)) = mestre {
        for n in e["ligar"].as_array().into_iter().flatten() {
            let n = txt(n);
            let g = pubs.iter().find(|p| p.0 == n).ok_or_else(|| format!("o mestre não publica '{n}'"))?.1.clone();
            let id = d.add_link("mestre", arq, &n, g);
            d.rename_param(id, &n).map_err(|e| format!("{n}: {e:?}"))?;
        }
    }
    for p in e["params"].as_array().into_iter().flatten() {
        let u = match p[2].as_str() {
            Some("g") => Unit::Angulo,
            Some("n") => Unit::Numero,
            _ => Unit::Comprimento,
        };
        let id = d.add_param(&txt(&p[0]), &txt(&p[1]), u).map_err(|x| format!("{p}: {x:?}"))?;
        if let Some(q) = d.params.iter_mut().find(|q| q.id == id) {
            q.comment = txt(&p[3]);
            q.published = e["publicar"].as_bool().unwrap_or(false);
        }
    }
    let vars = d.eval_params().map_err(|e| format!("{e:?}"))?;
    let mut m: HashMap<String, Id> = HashMap::new();
    m.insert("corpo".into(), d.active_collector);
    for i in e["itens"].as_array().into_iter().flatten() {
        let nome = txt(&i["id"]);
        let id = (|| -> R<Id> {
            Ok(match i["op"].as_str().unwrap_or("") {
                "corpo" => {
                    let id = if nome == "corpo" { d.active_collector } else { d.add_collector(&txt(&i["nome"])) };
                    d.active_collector = id;
                    if let Some(c) = d.collectors.iter_mut().find(|c| c.id == id) {
                        c.name = txt(&i["nome"]);
                        c.color = de(&i["cor"], &m)?;
                        c.finish = de(&i["acab"], &m)?;
                        c.visible = !i["oculto"].as_bool().unwrap_or(false);
                    }
                    if let Some(t) = i["transp"].as_u64() {
                        d.set_transparencia(id, t as u8);
                    }
                    id
                }
                "ref" => {
                    let id = d.add_geometry(de(&i["kind"], &m)?);
                    if let Some(r) = d.references.iter_mut().find(|r| r.id == id) {
                        r.name = nome.clone();
                        r.visible = i["visivel"].as_bool().unwrap_or(false);
                        r.published = i["publicado"].as_bool().unwrap_or(false);
                    }
                    id
                }
                "esboco" => esboco(&mut d, i, &m, &vars)?,
                "feat" => d.add_feature(de(&i["kind"], &m)?),
                x => return Err(format!("operação '{x}'")),
            })
        })()
        .map_err(|x| format!("{nome}: {x}"))?;
        if let Some(f) = d.feature_mut(id) {
            f.name = nome.clone();
            f.hidden = matches!(f.kind, FeatureKind::Sketch(_));
            if !i["cor"].is_null() {
                f.appearance = Some(Appearance { color: de(&i["cor"], &m)?, finish: de(&i["acab"], &m)?, texture: None });
            }
        }
        m.insert(nome, id);
    }
    Ok(d)
}

fn estado(d: &Document) -> Value {
    let r = recompute(d);
    let mut ruins = vec![];
    if let Some(e) = &r.param_error {
        ruins.push(json!(["parâmetros", "erro", e]));
    }
    for (id, s) in &r.status {
        match s {
            Status::Error(t) => ruins.push(json!([d.name_of(*id), "erro", t])),
            Status::Warning(t) => ruins.push(json!([d.name_of(*id), "aviso", t])),
            _ => {}
        }
    }
    let sh = fenkra_solidos::final_shape(d);
    let corpos: Vec<Value> = r.bodies.iter().map(|b| json!({ "nome": d.name_of(b.collector), "volume": b.mass.volume, "area": b.mass.area, "centro": b.mass.center, "faces": b.faces })).collect();
    json!({
        "ruins": ruins, "corpos": corpos,
        "valido": sh.as_ref().is_some_and(|s| s.is_valid()), "solido": sh.as_ref().is_some_and(|s| s.is_solid()),
        "caixa": sh.as_ref().and_then(|s| s.bbox()).map(|(a, b)| json!([a, b])), "ms": r.elapsed_ms,
    })
}

fn pecas(pasta: &Path, rot: &Value, filtro: &str) -> R<()> {
    let mut mestre = None;
    let mut erros = 0;
    for e in rot["pecas"].as_array().into_iter().flatten() {
        let arq = txt(&e["arquivo"]);
        let sou_mestre = e["publicar"].as_bool().unwrap_or(false);
        if !filtro.is_empty() && !sou_mestre && !filtro.split(',').any(|f| arq.starts_with(f)) {
            continue;
        }
        match criar_peca(e, &mestre) {
            Ok(d) => {
                std::fs::write(pasta.join(&arq), d.to_json()).map_err(|e| e.to_string())?;
                if sou_mestre {
                    mestre = Some((arq.clone(), fenkra_solidos::publications(&d)));
                    println!("{arq}: mestre com {} publicações {}", mestre.as_ref().map_or(0, |m| m.1.len()), estado(&d)["ruins"]);
                    continue;
                }
                let s = estado(&d);
                let ok = s["ruins"].as_array().is_some_and(|l| l.is_empty()) && s["valido"] == json!(true);
                erros += usize::from(!ok);
                println!("{} {arq} {s}", if ok { "OK   " } else { "RUIM " });
            }
            Err(x) => {
                erros += 1;
                println!("FALHA {arq}: {x}");
            }
        }
    }
    println!("peças com problema: {erros}");
    Ok(())
}

// ------------------------------------------------------------------------------- montagem

struct Oficina {
    a: Assembly,
    dir: PathBuf,
    cache: PartCache,
    nomes: HashMap<String, Id>,
}

impl Oficina {
    fn abrir(dir: &Path, arq: &str) -> R<Oficina> {
        let t = std::fs::read_to_string(dir.join(arq)).map_err(|e| format!("{arq}: {e}"))?;
        let a = Assembly::from_json(&t)?;
        let nomes = a.nodes.iter().map(|n| (n.name.clone(), n.id)).chain(a.joints.iter().map(|j| (j.name.clone(), j.id))).collect();
        Ok(Oficina { a, dir: dir.into(), cache: PartCache::default(), nomes })
    }

    fn arquivo(&self, id: Id) -> R<PathBuf> {
        match self.a.node(id).map(|n| &n.kind) {
            Some(NodeKind::Part { path }) => Ok(full_path(Some(&self.dir), path)),
            _ => Err(format!("componente {id:?}")),
        }
    }

    /// Elemento de um componente: face perto de um ponto da peça, plano da origem dela ou ponto. Com
    /// `chao`, a origem da montagem.
    fn elemento(&mut self, e: &Value, vars: &Vars) -> R<MateRef> {
        let c = txt(&e["c"]);
        let comp = if c == "ORIGEM" { ORIGEM } else { *self.nomes.get(&c).ok_or_else(|| format!("componente '{c}'"))? };
        if let Some(p) = e.get("plano").and_then(Value::as_str) {
            let n = match p { "XY" => [0., 0., 1.], "XZ" => [0., -1., 0.], _ => [1., 0., 0.] };
            return Ok(MateRef { comp, geom: Geom::Plane { p: [0.; 3], n }, pick: None, viva: None });
        }
        if let Some(p) = e.get("ponto") {
            return Ok(MateRef { comp, geom: Geom::Point(ponto(p, vars)?), pick: None, viva: None });
        }
        let q = ponto(&e["face"], vars)?;
        let arq = self.arquivo(comp)?;
        let lp = self.cache.get(&arq, true)?;
        let sh = lp.shape.as_ref().ok_or("sem forma")?;
        let (s, _) = sh.surface_near(q).map_err(|x| x.0)?;
        let d = norm(sub(s, q));
        if d > 0.5 {
            return Err(format!("{c}: a face mais perto de {q:.1?} está a {d:.2} mm, em {s:.1?}"));
        }
        let geom = geom_at(sh, s)?;
        let viva = viva_da_face(lp, s);
        if !matches!(viva, Some(releitura::Viva::Face { chave: Some(_), .. })) {
            println!("  aviso: face sem nome próprio em {c} {q:.1?}");
        }
        Ok(MateRef { comp, geom, pick: Some(s), viva })
    }

    /// Sistema da junta sobre o eixo de uma face cilíndrica, com origem no pé do ponto dado e a mesma
    /// referência de giro nas duas peças.
    fn quadro(&mut self, e: &Value, vars: &Vars) -> R<(JRef, Option<MateRef>)> {
        let r = self.elemento(e, vars)?;
        let Geom::Axis { p, d } = r.geom else { return Err(format!("{e}: a face não é cilíndrica")) };
        let z = unit(ponto(&e["dir"], vars)?);
        let d = unit(d);
        if (dot(z, d).abs() - 1.).abs() > 1e-4 {
            return Err(format!("{e}: o eixo da face é {d:.4?}"));
        }
        let z = if dot(z, d) < 0. { d.map(|x| -x) } else { d };
        let q = ponto(&e["em"], vars)?;
        let t = dot(sub(q, p), z);
        let o = [0, 1, 2].map(|i| p[i] + z[i] * t);
        let x0 = ponto(&e["x"], vars)?;
        let k = dot(x0, z);
        let x = unit([0, 1, 2].map(|i| x0[i] - z[i] * k));
        Ok((JRef { comp: r.comp, frame: JFrame { o, z, x } }, Some(r)))
    }

    fn salvar(&self, arq: &str) -> R<()> {
        std::fs::write(self.dir.join(arq), self.a.to_json()).map_err(|e| e.to_string())
    }
}

fn montar(pasta: &Path, rot: &Value) -> R<()> {
    let m = &rot["montagem"];
    let arq = txt(&m["arquivo"]);
    let mut o = Oficina { a: Assembly::new(&txt(&m["nome"])), dir: pasta.into(), cache: PartCache::default(), nomes: HashMap::new() };
    o.a.origem_oculta = true;
    let mestre = txt(&m["mestre"]);
    let pubs = fenkra_solidos::publications(o.cache.documento(&pasta.join(&mestre))?);
    let mut vars = Vars::new();
    for (n, g) in &pubs {
        if let LinkedGeo::Value(v) = g {
            vars.insert(n.clone(), *v);
        }
    }
    for n in m["parametros"].as_array().into_iter().flatten().map(txt) {
        let v = *vars.get(&n).ok_or_else(|| format!("parâmetro {n}"))?;
        o.a.importar_parametro(&mestre, &n, v);
    }
    for c in m["componentes"].as_array().into_iter().flatten() {
        let nome = txt(&c["nome"]);
        let mut pl = Placement::default();
        // de propósito fora do lugar: quem posiciona são as restrições
        if !c["em"].is_null() {
            pl.origin = ponto(&c["em"], &vars)?;
        }
        if !c["giro"].is_null() {
            pl = pl.moved([0.; 3], ponto(&c["giro"], &vars)?.map(f64::to_radians), pl.origin);
        }
        let id = o.a.add_component(&nome, NodeKind::Part { path: txt(&c["arquivo"]) }, pl, None);
        if let Some(n) = o.a.node_mut(id) {
            n.fixed = c["fixo"].as_bool().unwrap_or(false);
            n.visible = c["visivel"].as_bool().unwrap_or(true);
        }
        if c["esqueleto"].as_bool().unwrap_or(false) {
            o.a.esqueleto = Some(id);
        }
        o.nomes.insert(nome, id);
    }
    for r in m["restricoes"].as_array().into_iter().flatten() {
        let (a, b) = (o.elemento(&r["a"], &vars)?, o.elemento(&r["b"], &vars)?);
        let kind = match r["tipo"].as_str().unwrap_or("") {
            "contato" => MateKind::Contact,
            "coincidente" => MateKind::Coincident { flip: r["virar"].as_bool().unwrap_or(false) },
            "distancia" => MateKind::Distance(txt(&r["valor"])),
            "angulo" => MateKind::Angle(txt(&r["valor"])),
            "paralela" => MateKind::Parallel,
            t => return Err(format!("restrição '{t}'")),
        };
        if !par_valido(&kind, &a.geom, &b.geom) {
            return Err(format!("par sem sentido: {r}"));
        }
        let id = o.a.add_mate(kind, a, b);
        if let Some(x) = o.a.mates.last_mut() {
            x.lado_invertido = r["lado"].as_bool().unwrap_or(false);
            x.sentido = match r["sentido"].as_str() { Some("mesmo") => Sentido::Mesmo, Some("oposto") => Sentido::Oposto, _ => Sentido::Livre };
            if !r["nome"].is_null() {
                x.name = txt(&r["nome"]);
            }
        }
        let s = solve(&mut o.a);
        if !s.converged {
            println!("  não convergiu depois de {} (resíduo {:.3e})", o.a.name_of(id), s.residual);
        }
    }
    for j in m["juntas"].as_array().into_iter().flatten() {
        let ((a, fa), (b, fb)) = (o.quadro(&j["a"], &vars)?, o.quadro(&j["b"], &vars)?);
        let id = o.a.add_joint(JointKind::Revolute, a, b);
        if let Some(x) = o.a.joints.last_mut() {
            // o zero é o do projeto (referências alinhadas), não o da posição em que a peça entrou
            x.angle0 = 0.;
            x.len0 = 0.;
            x.zero = [0.; 3];
            x.fontes = [fa, fb];
            x.name = txt(&j["nome"]);
            if !j["limites"].is_null() {
                x.limites.angulo = Faixa::nova(num(&j["limites"][0], &vars)?, num(&j["limites"][1], &vars)?);
            }
        }
        o.nomes.insert(txt(&j["nome"]), id);
        let s = solve(&mut o.a);
        if !s.converged {
            println!("  não convergiu depois da junta {} (resíduo {:.3e})", txt(&j["nome"]), s.residual);
        }
        levar_a(&mut o.a, id, Grau::Giro, 0.);
    }
    for c in m["acoplamentos"].as_array().into_iter().flatten() {
        let pega = |k: &str| o.nomes.get(&txt(&c[k])).copied().ok_or_else(|| format!("junta {}", c[k]));
        let (a, b) = (pega("a")?, pega("b")?);
        o.a.add_coupling(CouplingKind::Gear, a, b, &txt(&c["razao"]));
        if let Some(x) = o.a.couplings.last_mut() {
            x.name = txt(&c["nome"]);
        }
    }
    // encaixar uma peça que entrou deslocada pode girar as juntas livres vizinhas: o neutro é zero em todas
    for id in o.a.joints.iter().map(|j| j.id).collect::<Vec<_>>() {
        let s = levar_a(&mut o.a, id, Grau::Giro, 0.);
        if !s.converged {
            println!("  {} não voltou ao zero (resíduo {:.3e})", o.a.name_of(id), s.residual);
        }
    }
    let s = solve(&mut o.a);
    println!("montagem: convergiu={} resíduo={:.2e} graus livres={}", s.converged, s.residual, s.dof);
    for p in m["posicoes"].as_array().into_iter().flatten() {
        let antes = o.a.clone();
        for v in p["juntas"].as_array().into_iter().flatten() {
            let id = *o.nomes.get(&txt(&v[0])).ok_or_else(|| format!("junta {}", v[0]))?;
            let s = levar_a(&mut o.a, id, Grau::Giro, num(&v[1], &vars)?);
            if !s.converged {
                println!("  posição {}: não convergiu em {}", p["nome"], v[0]);
            }
        }
        o.a.nova_posicao(&txt(&p["nome"]));
        let ps = o.a.posicoes.clone();
        o.a = antes;
        o.a.posicoes = ps;
    }
    o.a.renumber();
    o.salvar(&arq)?;
    println!("{}", resumo(&mut o));
    Ok(())
}

/// Situação da montagem: contagens, liberdade por componente, caixa e referências perdidas.
fn resumo(o: &mut Oficina) -> Value {
    let s = solve(&mut o.a);
    let dof = dof_per_comp(&o.a);
    let livres: Vec<Value> = o.a.nodes.iter().filter(|n| dof.get(&n.id).copied().unwrap_or(0) > 0).map(|n| json!([n.name, dof[&n.id]])).collect();
    let perdidas: Vec<String> = o.a.mates.iter().filter(|m| releitura::perdida(&m.a) || releitura::perdida(&m.b)).map(|m| m.name.clone())
        .chain(o.a.joints.iter().filter(|j| j.fontes.iter().flatten().any(releitura::perdida)).map(|j| j.name.clone())).collect();
    let mut pecas = vec![];
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    let nos: Vec<(Id, String, Placement, bool)> = o.a.nodes.iter().map(|n| (n.id, n.name.clone(), n.placement, n.visible)).collect();
    for (id, nome, pl, visivel) in nos {
        let Ok(f) = o.arquivo(id) else { continue };
        let sh = match o.cache.get(&f, true) { Ok(p) => p.shape.clone(), Err(e) => { pecas.push(json!({ "nome": nome, "erro": e })); continue } };
        let Some(p) = sh.and_then(|s| view::posicionado(s, &pl)) else { continue };
        // a caixa do kernel tem folga nas superfícies livres: a medida sai da malha fina
        let mut cx: Option<(V3, V3)> = None;
        if let Ok(m) = p.mesh_angle(0.2, 0.1) {
            for v in m.positions.chunks_exact(3) {
                let v = [v[0] as f64, v[1] as f64, v[2] as f64];
                let (a, b) = cx.unwrap_or((v, v));
                cx = Some(([0, 1, 2].map(|i| a[i].min(v[i])), [0, 1, 2].map(|i| b[i].max(v[i]))));
            }
        }
        let g = p.mass();
        if let (Some((a, b)), true) = (cx, visivel) {
            for i in 0..3 {
                lo[i] = lo[i].min(a[i]);
                hi[i] = hi[i].max(b[i]);
            }
        }
        pecas.push(json!({ "nome": nome, "origem": pl.origin, "rot": pl.rot, "volume": g.volume, "area": g.area, "centro": g.center, "min": cx.map(|c| c.0), "max": cx.map(|c| c.1) }));
    }
    json!({
        "convergiu": s.converged, "residuo": s.residual, "graus": s.dof, "falhas": s.failed.iter().map(|i| o.a.name_of(*i)).collect::<Vec<_>>(),
        "livres": livres, "perdidas": perdidas, "restricoes": o.a.mates.len(), "juntas": o.a.joints.len(), "acoplamentos": o.a.couplings.len(),
        "componentes": o.a.nodes.len(), "fixos": o.a.nodes.iter().filter(|n| n.fixed).map(|n| n.name.clone()).collect::<Vec<_>>(),
        "min": lo, "max": hi, "pecas": pecas,
    })
}

/// Interferências da posição atual; com `antes`, só dos componentes que saíram do lugar.
fn interferir(o: &mut Oficina, antes: Option<&Assembly>) -> Vec<Value> {
    let a = o.a.clone();
    let saiu = |n: &&Node| antes.and_then(|x| x.node(n.id)).is_some_and(|v| (0..3).any(|i| (v.placement.origin[i] - n.placement.origin[i]).abs() > 1e-6 || (0..3).any(|j| (v.placement.rot[i][j] - n.placement.rot[i][j]).abs() > 1e-7)));
    let escolhidas = a.nodes.iter().filter(saiu).map(|n| n.id).collect();
    let escopo = if antes.is_some() { Escopo::ContraAsDemais } else { Escopo::Toda };
    analisar(&a, Some(&o.dir), &mut o.cache, &OpcoesInterf { tol: 1., escopo, escolhidas, ..Default::default() })
        .iter()
        .map(|x| json!([x.a.nome, x.b.nome, (x.volume * 10.).round() / 10., x.caixa]))
        .collect()
}

/// Menor altura de uma peça na posição atual.
fn altura_minima(o: &mut Oficina, nome: &str) -> Option<f64> {
    let id = *o.nomes.get(nome)?;
    let (f, pl) = (o.arquivo(id).ok()?, o.a.node(id)?.placement);
    let p = o.cache.get(&f, true).ok()?;
    p.result.bodies.iter().flat_map(|b| b.mesh.positions.chunks_exact(3)).map(|v| pl.point([v[0] as f64, v[1] as f64, v[2] as f64])[2]).min_by(f64::total_cmp)
}

fn conferir(pasta: &Path, arq: &str) -> R<Value> {
    let mut o = Oficina::abrir(pasta, arq)?;
    let mut problemas = vec![];
    let mut vistos = vec![];
    for id in o.a.nodes.iter().map(|n| n.id).collect::<Vec<_>>() {
        let f = o.arquivo(id)?;
        if vistos.contains(&f) || o.a.esqueleto == Some(id) {
            continue;
        }
        let d = o.cache.documento(&f)?.clone();
        let s = estado(&d);
        if s["ruins"].as_array().is_some_and(|l| !l.is_empty()) || s["valido"] != json!(true) {
            problemas.push(json!([f.file_name().map(|x| x.to_string_lossy().to_string()), s["ruins"], s["valido"]]));
        }
        vistos.push(f);
    }
    let r = resumo(&mut o);
    let mut casos = vec![json!(["neutra", interferir(&mut o, None)])];
    let base = o.a.clone();
    let juntas: Vec<(Id, String, Faixa)> = base.joints.iter().map(|j| (j.id, j.name.clone(), j.limites.angulo)).collect();
    for (id, nome, fx) in juntas {
        let alvos = if fx.ligada() { vec![fx.min.valor, fx.max.valor] } else { vec![45., 60., 90., 180.] };
        for v in alvos {
            eprintln!("{nome} em {v}");
            o.a = base.clone();
            let s = levar_a(&mut o.a, id, Grau::Giro, v);
            let pl: HashMap<Id, Placement> = o.a.nodes.iter().map(|n| (n.id, n.placement)).collect();
            let foi: Vec<(String, f64)> = o.a.joints.iter().filter_map(|j| kin::measure(j, &pl).map(|m| (j.name.clone(), (m.0 * 100.).round() / 100.))).filter(|m| m.1.abs() > 0.05).collect();
            let helice = altura_minima(&mut o, "Hélice");
            casos.push(json!([format!("{nome} em {v}°"), interferir(&mut o, Some(&base)), { "convergiu": s.converged, "residuo": s.residual, "moveu": foi, "helice_z_min": helice }]));
        }
    }
    o.a = base.clone();
    for p in &base.posicoes {
        o.a = base.clone();
        let s = posicoes::aplicar(&mut o.a, p);
        casos.push(json!([format!("posição {}", p.nome), interferir(&mut o, Some(&base)), { "convergiu": s.converged, "residuo": s.residual }]));
    }
    Ok(json!({ "problemas": problemas, "resumo": r, "casos": casos }))
}

fn mudar(pasta: &Path, arq: &str, trocas: &[String]) -> R<Value> {
    let mut o = Oficina::abrir(pasta, arq)?;
    let mestre = o.a.esqueleto.map(|e| o.arquivo(e)).transpose()?.ok_or("a montagem não tem mestre")?;
    let mut d = o.cache.documento(&mestre)?.clone();
    for t in trocas {
        let (n, e) = t.split_once('=').ok_or("use NOME=EXPR")?;
        d.params.iter_mut().find(|p| p.name == n).ok_or_else(|| format!("parâmetro {n}"))?.expr = e.into();
    }
    links::gravar_peca(&mestre, &d, &mut o.cache)?;
    let a = o.a.clone();
    let rel = links::atualizar(&a, Some(&o.dir), &mut o.cache, links::Gatilho::Manual);
    let pr = parametros::atualizar(&mut o.a, Some(&o.dir.clone()), &mut o.cache);
    let dir = o.dir.clone();
    refresh_refs(&mut o.a, &mut o.cache, Some(&dir));
    solve(&mut o.a);
    o.salvar(arq)?;
    let r = resumo(&mut o);
    Ok(json!({ "pecas_atualizadas": rel.pecas.len(), "links_soltos": rel.pendurados, "parametros": pr.mudaram, "resumo": r }))
}

// ------------------------------------------------------------------------------- imagem

mod foto {
    use super::*;
    use fenkra_render::amostra::para_linear;
    use fenkra_render::imagem::{fios, imagem, Revelacao, Tom};
    use fenkra_render::luz::{Ambiente, Luz};
    use fenkra_render::tracador::{Ajustes, Preparada};
    use fenkra_render::{Affine3A, Camera, Cena, Fundo, Malha, Material, Objeto, Piso, Vec3};

    fn material(a: Appearance, transp: u8) -> Material {
        let (metal, rugosidade, vidro) = match a.finish {
            Finish::Fosco => (0., 0.9, 0.),
            Finish::Acetinado => (0., 0.42, 0.),
            Finish::Brilhante => (0., 0.22, 0.),
            Finish::MetalEscovado => (1., 0.36, 0.),
            Finish::MetalPolido => (1., 0.1, 0.),
            Finish::Borracha => (0., 0.8, 0.),
            Finish::Vidro => (0., 0., 0.8),
        };
        Material { cor: Vec3::from(a.color.map(|x| para_linear(x as f32 / 255.))), metal, rugosidade, transparencia: f32::max(vidro, transp as f32 / 100.), ior: if vidro > 0. { 1.05 } else { 1.5 }, ..Default::default() }
    }

    fn cena(o: &mut Oficina) -> R<Cena> {
        let mut c = Cena { materiais: vec![], ..Default::default() };
        let nos: Vec<Node> = o.a.nodes.iter().filter(|n| n.visible).cloned().collect();
        for n in nos {
            let f = o.arquivo(n.id)?;
            let lp = o.cache.get(&f, false)?;
            let col = |x: V3| Vec3::from(n.placement.dir(x).map(|v| v as f32));
            let pos = Affine3A::from_cols(col([1., 0., 0.]).into(), col([0., 1., 0.]).into(), col([0., 0., 1.]).into(), Vec3::from(n.placement.origin.map(|v| v as f32)).into());
            for b in &lp.result.bodies {
                let Some(k) = lp.doc.collectors.iter().find(|k| k.id == b.collector).filter(|k| k.visible) else { continue };
                let base = Appearance { color: k.color, finish: k.finish, texture: None };
                let tr = lp.doc.transparencia(b.collector).unwrap_or(0);
                let mut grupos: Vec<(Appearance, Vec<[u32; 3]>)> = vec![];
                let m = &b.mesh;
                for i in 0..m.face_ranges.len() {
                    let ap = b.face_owner.get(i).and_then(|d| lp.doc.feature(*d)).and_then(|x| x.appearance).unwrap_or(base);
                    let (a, z) = (m.face_ranges[i] as usize, m.face_ranges.get(i + 1).map_or(m.indices.len(), |x| *x as usize));
                    let t = m.indices[a..z].chunks_exact(3).map(|t| [t[0], t[1], t[2]]);
                    match grupos.iter_mut().find(|g| g.0 == ap) {
                        Some(g) => g.1.extend(t),
                        None => grupos.push((ap, t.collect())),
                    }
                }
                let v3 = |l: &[f32]| l.chunks_exact(3).map(|v| Vec3::new(v[0], v[1], v[2])).collect::<Vec<_>>();
                for (ap, tris) in grupos {
                    c.materiais.push(material(ap, tr));
                    c.objetos.push(Objeto { malha: Malha::nova(v3(&m.positions), v3(&m.normals), tris), posicao: pos, material: c.materiais.len() - 1, chave: n.id.0 });
                }
            }
        }
        Ok(c)
    }

    pub fn tirar(pasta: &Path, arq: &str, saida: &Path, lista: &Value) -> R<()> {
        std::fs::create_dir_all(saida).map_err(|e| e.to_string())?;
        let mut o = Oficina::abrir(pasta, arq)?;
        o.cache.set_qualidade(QualidadeMalha { desvio_rel: 0.0004, angulo_graus: 8. });
        let base = o.a.clone();
        for f in lista.as_array().into_iter().flatten() {
            o.a = base.clone();
            if let Some(p) = f["posicao"].as_str() {
                let p = o.a.posicoes.iter().find(|x| x.nome == p).cloned().ok_or_else(|| format!("posição {p}"))?;
                posicoes::aplicar(&mut o.a, &p);
            }
            if let Some(so) = f["so"].as_array() {
                let so: Vec<String> = so.iter().map(txt).collect();
                o.a.nodes.iter_mut().for_each(|n| n.visible = so.contains(&n.name));
            }
            let mut c = cena(&mut o)?;
            let (lo, hi) = c.caixa().ok_or("nada para mostrar")?;
            let vz = Vars::new();
            let v = |k: &str, padrao: Vec3| -> R<Vec3> { if f[k].is_null() { Ok(padrao) } else { Ok(Vec3::from(ponto(&f[k], &vz)?.map(|x| x as f32))) } };
            let alvo = v("alvo", (lo + hi) / 2.)?;
            let dir = v("de", Vec3::new(1., -1.6, 0.7))?.normalize();
            let cima = v("cima", Vec3::Z)?;
            let (l, a) = (f["l"].as_u64().unwrap_or(1600) as u32, f["a"].as_u64().unwrap_or(900) as u32);
            let orto = f["orto"].as_bool().unwrap_or(false);
            let frente = -dir;
            let direita = frente.cross(cima).normalize();
            let up = direita.cross(frente);
            // enquadra pelos vértices, com o alvo no meio da imagem
            let mut cx = [f32::MAX, f32::MIN, f32::MAX, f32::MIN];
            for ob in &c.objetos {
                for p in &ob.malha.pos {
                    let p = ob.posicao.transform_point3(*p) - alvo;
                    let (x, y) = (p.dot(direita), p.dot(up));
                    cx = [cx[0].min(x), cx[1].max(x), cx[2].min(y), cx[3].max(y)];
                }
            }
            let alvo = if f["alvo"].is_null() { alvo + direita * ((cx[0] + cx[1]) / 2.) + up * ((cx[2] + cx[3]) / 2.) } else { alvo };
            let (mx, my) = ((cx[1] - cx[0]) / 2., (cx[3] - cx[2]) / 2.);
            let zoom = f["zoom"].as_f64().unwrap_or(1.) as f32;
            let meia = my.max(mx * a as f32 / l as f32) * 1.08 / zoom;
            let fov = f["fov"].as_f64().unwrap_or(22.) as f32;
            let tan = (fov.to_radians() / 2.).tan();
            let mut cam = Camera::olhando(alvo + dir * (meia / tan), alvo, cima, fov.to_radians());
            if orto {
                cam.orto = true;
                cam.meia_altura = meia;
                cam.olho = alvo + dir * 30000.;
            }
            c.camera = cam;
            c.ambiente = Arc::new(Ambiente::Ceu { chao: Vec3::splat(0.32), horizonte: Vec3::splat(0.62), zenite: Vec3::new(0.62, 0.68, 0.78) });
            let sol = v("sol", Vec3::new(0.6, -0.7, 1.3))?.normalize();
            c.luzes = vec![Luz::Sol { direcao: sol, meio_angulo: 0.05, irradiancia: Vec3::new(1.5, 1.44, 1.34) * f["luz"].as_f64().unwrap_or(1.) as f32 }];
            if f["chao"].as_bool().unwrap_or(true) {
                c.piso = Piso::Sombra { z: f["z_chao"].as_f64().unwrap_or(0.) as f32 };
            }
            c.fundo = Fundo::Degrade([0.90, 0.91, 0.92], [0.76, 0.81, 0.87]);
            let n = f["amostras"].as_u64().unwrap_or(96) as u32;
            let im = imagem(&Preparada::nova(c), &Ajustes::default(), &Revelacao { exposicao: f["exposicao"].as_f64().unwrap_or(0.) as f32, tom: Tom::Suave, ..Default::default() }, l, a, n, fios().saturating_sub(2).max(1));
            let destino = saida.join(txt(&f["arquivo"]));
            fenkra_render::saida::gravar(&im, &destino)?;
            println!("{}", destino.display());
        }
        Ok(())
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let ler = |p: &str| -> R<Value> { serde_json::from_str(&std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"))?).map_err(|e| format!("{p}: {e}")) };
    let r = (|| -> R<()> {
        let pasta = PathBuf::from(a.get(1).ok_or("falta a pasta")?);
        let arg = |i: usize| a.get(i).map(String::as_str).ok_or("falta argumento");
        match a[0].as_str() {
            "pecas" => pecas(&pasta, &ler(arg(2)?)?, a.get(3).map_or("", String::as_str)),
            "montar" => montar(&pasta, &ler(arg(2)?)?),
            "conferir" => {
                println!("{}", conferir(&pasta, arg(2)?)?);
                Ok(())
            }
            "mudar" => {
                println!("{}", mudar(&pasta, arg(2)?, &a[3..])?);
                Ok(())
            }
            "foto" => foto::tirar(&pasta, arg(2)?, Path::new(arg(3)?), &ler(arg(4)?)?),
            x => Err(format!("comando '{x}'")),
        }
    })();
    if let Err(e) = r {
        println!("ERRO {e}");
        std::process::exit(1);
    }
}
