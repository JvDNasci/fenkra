// SPDX-License-Identifier: LGPL-2.1-or-later
//! Membro estrutural como coletor (B490). Um `StructMember` com várias linhas guia é o coletor: os
//! parâmetros são um só, então mudar família, medida, orientação ou encaixe nele muda todos.
//!
//! Aqui ficam as operações que trocam uma linha de dono: [`soltar`] (vira comando independente) e
//! [`incorporar`] (entra num coletor e herda a configuração dele). O identificador de um membro para
//! o resto do documento é o par (comando, trecho): cantos, âncoras de placa e reforço e chaves de
//! face guardam esse par, e por isso tudo é remapeado junto.

use super::*;
use serde_json::Value;

/// Uma linha do coletor: um item da lista de guias, ou vários unidos na caixa.
#[derive(Clone, Debug, PartialEq)]
pub struct Linha {
    /// índices em `StructMember::paths`
    pub itens: Vec<usize>,
    /// trechos (na ordem em que o recálculo corta as guias) que esta linha gera
    pub trechos: Vec<usize>,
}

/// Por que a operação não pode ser feita. O texto é a chave de tradução.
#[derive(Clone, Debug, PartialEq)]
pub enum Recusa {
    NaoEMembro,
    LinhaUnica,
    LinhaNaoExiste,
    OutroCorpo,
    /// a ordem de recálculo seria violada; traz o nome do comando
    Ordem(String),
    /// uma guia não resolve: a mensagem do recálculo
    Guia(String),
}

impl Recusa {
    pub fn texto(&self) -> &'static str {
        match self {
            Recusa::NaoEMembro => "Só membros estruturais entram num coletor de membros",
            Recusa::LinhaUnica => "O membro tem uma linha só: já é independente",
            Recusa::LinhaNaoExiste => "Essa linha não existe mais no membro",
            Recusa::OutroCorpo => "Os membros são de corpos diferentes",
            Recusa::Ordem(_) => "A ordem violaria a dependência de",
            Recusa::Guia(_) => "Uma linha guia do membro não resolve",
        }
    }
    pub fn detalhe(&self) -> &str {
        match self {
            Recusa::Ordem(n) | Recusa::Guia(n) => n,
            _ => "",
        }
    }
}

fn membro(doc: &Document, id: Id) -> Option<&StructMember> {
    match doc.feature(id).map(|f| &f.kind) {
        Some(FeatureKind::StructMember(m)) => Some(m),
        _ => None,
    }
}

fn membro_mut(doc: &mut Document, id: Id) -> Option<&mut StructMember> {
    match doc.feature_mut(id).map(|f| &mut f.kind) {
        Some(FeatureKind::StructMember(m)) => Some(m),
        _ => None,
    }
}

fn leitura(doc: &Document) -> Ctx<'_> {
    Ctx {
        doc,
        vars: doc.eval_params().unwrap_or_default(),
        qualidade: Default::default(),
        bodies: HashMap::new(),
        sketches: HashMap::new(),
        status: HashMap::new(),
        tools: HashMap::new(),
        memo: RefCell::new(HashMap::new()),
        suportes: Default::default(),
        chave_suportes: 0,
        notes: Default::default(),
        body_sig: HashMap::new(),
        last_sheet: None,
        sheet_maps: vec![],
        cut_outlines: vec![],
        malhas: HashMap::new(),
        roscas: vec![],
        previas: vec![],
        conformacoes: vec![],
        leve: None,
        relatorios_forma: vec![],
        formas_resolvidas: vec![],
        steps: HashMap::new(),
        miter_next: false,
        promoted: RefCell::new(None),
        aviso_cantos: RefCell::new(None),
    }
}

/// Grupos de itens de `paths` que formam cada linha, sem calcular geometria (para a árvore): as
/// junções feitas na caixa agrupam, o resto é um item por linha.
pub fn itens_das_linhas(doc: &Document, id: Id) -> Vec<Vec<usize>> {
    let Some(m) = membro(doc, id) else { return vec![] };
    let juncoes = doc.dados_campo(id, "caminhos").map(|d| d.juncoes.as_slice()).unwrap_or(&[]);
    let mut out: Vec<Vec<usize>> = vec![];
    for i in 0..m.paths.len() {
        if out.iter().any(|x| x.contains(&i)) {
            continue;
        }
        match juncoes.iter().find(|g| g.contains(&i)) {
            Some(g) => out.push(g.iter().copied().filter(|x| *x < m.paths.len()).collect()),
            None => out.push(vec![i]),
        }
    }
    out
}

/// Linhas do coletor com os trechos que cada uma gera.
pub fn linhas(doc: &Document, id: Id) -> Result<Vec<Linha>, Recusa> {
    let m = membro(doc, id).ok_or(Recusa::NaoEMembro)?;
    let cx = leitura(doc);
    let refs: Vec<&CurveRef> = m.paths.iter().collect();
    let guias = cx.curvas_do_campo(id, "caminhos", &refs, 0).map_err(Recusa::Guia)?;
    let pernas = cx.pernas_do_caminho(id, m).map_err(Recusa::Guia)?;
    Ok(guias
        .into_iter()
        .enumerate()
        .map(|(k, g)| Linha { itens: g.itens, trechos: pernas.iter().enumerate().filter(|(_, p)| p.0 == k).map(|(i, _)| i).collect() })
        .collect())
}

/// Trechos gerados por cada comando de membro (0 quando as guias não resolvem).
fn quantos_trechos(doc: &Document, id: Id) -> usize {
    linhas(doc, id).map(|l| l.iter().map(|x| x.trechos.len()).sum()).unwrap_or_else(|_| membro(doc, id).map_or(0, |m| m.paths.len()))
}

/// Um trecho de membro: (comando, índice).
type Trecho = (Id, usize);

#[derive(Clone, Copy)]
struct Regra {
    a: Trecho,
    b: Trecho,
    modo: CornerMode,
    a_continua: bool,
    folga: f64,
    fit: FitOptions,
}

/// Tratamento que o recálculo aplica hoje em cada par de trechos que envolve `ids`.
fn regras(doc: &Document, ids: &[Id]) -> Vec<Regra> {
    let cx = leitura(doc);
    let linhas = cx.all_member_lines();
    let mut out = vec![];
    for x in 0..linhas.len() {
        for y in x + 1..linhas.len() {
            let (a, b) = (&linhas[x], &linhas[y]);
            if !ids.contains(&a.0) && !ids.contains(&b.0) {
                continue;
            }
            if shared_end(&a.3, &b.3).is_none() && t_junction(&a.3, &b.3).is_none() && t_junction(&b.3, &a.3).is_none() {
                continue;
            }
            let Ok((modo, a_continua, folga)) = cx.joint_rule((a.0, a.1, a.2), (b.0, b.1, b.2)) else { continue };
            out.push(Regra { a: (a.0, a.1), b: (b.0, b.1), modo, a_continua, folga, fit: cx.joint_fit((a.0, a.1, a.2), (b.0, b.1, b.2)) });
        }
    }
    out
}

/// Grava regra própria onde o novo dono mudaria o resultado do canto (quem continua, folga, encaixe).
fn preservar_cantos(doc: &mut Document, antes: &[Regra], novo: &dyn Fn(Trecho) -> Trecho) {
    let ids: Vec<Id> = antes.iter().flat_map(|r| [novo(r.a).0, novo(r.b).0]).collect();
    // a regra própria de um par não muda a dos outros: basta calcular uma vez
    let agora = regras(doc, &ids);
    for r in antes {
        let (a, b) = (novo(r.a), novo(r.b));
        let Some(h) = agora.iter().find(|h| (h.a == a && h.b == b) || (h.a == b && h.b == a)) else { continue };
        let a_continua = if h.a == a { h.a_continua } else { !h.a_continua };
        let para_no_outro = matches!(r.modo, CornerMode::Aparar | CornerMode::Encaixe);
        let folga_igual = (h.folga - r.folga).abs() < 1e-9;
        if h.modo == r.modo && folga_igual && (!para_no_outro || a_continua == r.a_continua) && (r.modo != CornerMode::Encaixe || h.fit == r.fit) {
            continue;
        }
        // a dobra de tubo não atravessa dois comandos: o canto vira meia-esquadria
        let modo = if r.modo == CornerMode::Dobra && a.0 != b.0 { CornerMode::MeiaEsquadria } else { r.modo };
        let continua = if r.a_continua { a } else { b };
        crate::st_cantos::definir_regra(doc, a, b, Some(modo), Some(continua), Some(format!("{}", r.folga)));
        if modo == CornerMode::Encaixe {
            for dono in [a, b] {
                let outro = if dono == a { b } else { a };
                if let Some(j) = membro_mut(doc, dono.0).and_then(|m| m.joints.iter_mut().find(|j| j.mine == dono.1 && j.other == outro.0 && j.other_path == outro.1)) {
                    j.fit = Some(r.fit);
                }
            }
        }
    }
}

/// Reescreve as regras de canto, as âncoras de ponta e as junções para os novos donos dos trechos.
fn remapear_trechos(doc: &mut Document, novo: &dyn Fn(Trecho) -> Trecho) {
    let mut mudam: Vec<(Id, StructJoint)> = vec![];
    for f in doc.features.iter_mut() {
        let dono = f.id;
        for a in f.ancoras.iter_mut() {
            if let ChaveAncora::PontaMembro { membro, trecho, .. } = &mut a.chave {
                let (m, t) = novo((*membro, *trecho as usize));
                *membro = m;
                *trecho = t as u32;
            }
        }
        let FeatureKind::StructMember(m) = &mut f.kind else { continue };
        for mut j in std::mem::take(&mut m.joints) {
            let (meu, outro) = (novo((dono, j.mine)), novo((j.other, j.other_path)));
            j.mine = meu.1;
            j.other = outro.0;
            j.other_path = outro.1;
            // a dobra só existe entre linhas do mesmo comando
            if j.mode == CornerMode::Dobra && meu.0 != outro.0 {
                j.mode = CornerMode::MeiaEsquadria;
                j.bend = None;
            }
            mudam.push((meu.0, j));
        }
    }
    for (dono, j) in mudam {
        if let Some(m) = membro_mut(doc, dono) {
            m.joints.push(j);
        }
    }
}

/// Onde a chave de face ou aresta guarda o ponto escolhido (para saber de qual trecho ela é).
fn ponto_de(v: &Value) -> Option<V3> {
    let p3 = |v: &Value| -> Option<V3> {
        let a = v.as_array()?;
        (a.len() == 3).then(|| [a[0].as_f64().unwrap_or(f64::NAN), a[1].as_f64().unwrap_or(f64::NAN), a[2].as_f64().unwrap_or(f64::NAN)])
    };
    v.get("ponto").or_else(|| v.get("point")).and_then(p3).or_else(|| {
        let pts = v.get("pts")?.as_array()?;
        if pts.len() == 2 {
            Some(geo3d::lerp(p3(&pts[0])?, p3(&pts[1])?, 0.5))
        } else {
            p3(pts.get(pts.len() / 2)?)
        }
    })
}

/// Percorre o documento serializado trocando o dono das chaves de face (`owner`).
fn trocar_donos(v: &mut Value, dica: Option<V3>, dono: &dyn Fn(&FaceKey, Option<V3>) -> Option<Id>) -> bool {
    match v {
        Value::Object(o) => {
            if o.contains_key("owner") && o.contains_key("role") && o.contains_key("normal_or_axis") {
                let Ok(k) = serde_json::from_value::<FaceKey>(v.clone()) else { return false };
                let Some(novo) = dono(&k, dica) else { return false };
                return match serde_json::to_value(novo) {
                    Ok(n) => {
                        v["owner"] = n;
                        true
                    }
                    Err(_) => false,
                };
            }
            let dica = ponto_de(v).or(dica);
            // listas paralelas: `faces[i]` é o ponto de `face_keys[i]`
            let faces = v.get("faces").cloned();
            let mut mudou = false;
            let Value::Object(o) = v else { return false };
            for (nome, x) in o.iter_mut() {
                if let (true, Value::Array(a)) = (nome == "face_keys", &mut *x) {
                    for (i, k) in a.iter_mut().enumerate() {
                        let p = faces.as_ref().and_then(|f| f.get(i)).and_then(|p| ponto_de(&serde_json::json!({ "ponto": p })));
                        mudou |= trocar_donos(k, p.or(dica), dono);
                    }
                } else {
                    mudou |= trocar_donos(x, dica, dono);
                }
            }
            mudou
        }
        Value::Array(a) => a.iter_mut().fold(false, |m, x| trocar_donos(x, dica, dono) | m),
        _ => false,
    }
}

fn reescrever<T: serde::Serialize + serde::de::DeserializeOwned>(x: &mut T, dono: &dyn Fn(&FaceKey, Option<V3>) -> Option<Id>) {
    let Ok(mut v) = serde_json::to_value(&*x) else { return };
    if trocar_donos(&mut v, None, dono) {
        if let Ok(n) = serde_json::from_value(v) {
            *x = n;
        }
    }
}

fn remapear_chaves(doc: &mut Document, dono: &dyn Fn(&FaceKey, Option<V3>) -> Option<Id>) {
    for f in doc.features.iter_mut() {
        reescrever(&mut f.kind, dono);
        reescrever(&mut f.ancoras, dono);
    }
    reescrever(&mut doc.references, dono);
    reescrever(&mut doc.pmi, dono);
}

/// A chave de face, do ponto `p`, está num sólido de um dos trechos soltos?
fn e_do_solto(solidos: &[MemberSolid], soltos: &[usize], k: &FaceKey, p: Option<V3>) -> bool {
    let Some(p) = p else { return false };
    let mut melhor: Option<(f64, usize)> = None;
    for s in solidos {
        let d = geo3d::sub(p, s.frame.origin);
        let local = [geo3d::dot(d, s.frame.x), geo3d::dot(d, s.frame.y()), geo3d::dot(d, s.frame.normal)];
        let Ok(Some(j)) = s.shape.face_index(local, 1.0) else { continue };
        // no canto duas peças se tocam: vale a face de área mais parecida com a da chave
        let erro = s.shape.topology().ok().and_then(|t| t.faces.get(j).map(|f| (f.area - k.area).abs())).unwrap_or(f64::MAX);
        if melhor.is_none_or(|m| erro < m.0) {
            melhor = Some((erro, s.index));
        }
    }
    melhor.is_some_and(|(_, i)| soltos.contains(&i))
}

fn nome_livre(doc: &Document, base: &str) -> String {
    (2..).map(|i| format!("{base} ({i})")).find(|n| !doc.name_taken(n)).unwrap_or_else(|| base.to_string())
}

/// Solta a linha que contém o item `item` de `paths`: ela vira um comando próprio, logo depois do
/// coletor, com os parâmetros atuais e os cantos como estavam. Devolve o comando novo.
pub fn soltar(doc: &mut Document, id: Id, item: usize) -> Result<Id, Recusa> {
    let todas = linhas(doc, id)?;
    if todas.len() < 2 {
        return Err(Recusa::LinhaUnica);
    }
    let linha = todas.iter().find(|l| l.itens.contains(&item)).ok_or(Recusa::LinhaNaoExiste)?.clone();
    let idx = doc.feature_index(id).ok_or(Recusa::NaoEMembro)?;
    let base = doc.features[idx].clone();
    let m = membro(doc, id).ok_or(Recusa::NaoEMembro)?.clone();
    let antes = regras(doc, &[id]);
    let solidos: Vec<MemberSolid> = structural_members(doc).into_iter().filter(|s| s.feature == id && s.kind == StructItem::Member).collect();

    let novo_id = doc.alloc();
    let soltos = linha.trechos.clone();
    let total: usize = todas.iter().map(|l| l.trechos.len()).sum();
    let ficam: Vec<usize> = (0..total).filter(|t| !soltos.contains(t)).collect();
    let novo = |t: Trecho| -> Trecho {
        if t.0 != id {
            return t;
        }
        match soltos.iter().position(|x| *x == t.1) {
            Some(i) => (novo_id, i),
            None => (id, ficam.iter().position(|x| *x == t.1).unwrap_or(t.1)),
        }
    };

    let mut solto = m.clone();
    solto.paths = linha.itens.iter().filter_map(|i| m.paths.get(*i).cloned()).collect();
    solto.joints = vec![];
    let resto: Vec<CurveRef> = m.paths.iter().enumerate().filter(|(i, _)| !linha.itens.contains(i)).map(|(_, p)| p.clone()).collect();

    let nome = nome_livre(doc, &base.name);
    let f = Feature { id: novo_id, name: nome, kind: FeatureKind::StructMember(solto), ..base.clone() };
    let pos = doc.features[..=idx].iter().filter(|g| g.target == base.target && !doc.is_free(g)).count();
    doc.features.insert(idx + 1, f);
    if idx + 1 <= doc.rollback {
        doc.rollback += 1;
    }
    if let Some(mk) = doc.collectors.iter_mut().find(|c| c.id == base.target).and_then(|c| c.marker.as_mut()) {
        if pos <= *mk {
            *mk += 1;
        }
    }
    remapear_trechos(doc, &novo);
    if let Some(mm) = membro_mut(doc, id) {
        mm.paths = resto;
    }

    // junções do campo "caminhos": as do coletor seguem os itens; a linha solta continua unida
    if let Some(mut d) = doc.dados_campo(id, "caminhos").cloned() {
        let mut k = 0;
        let indice: Vec<Option<usize>> = (0..m.paths.len()).map(|i| (!linha.itens.contains(&i)).then(|| { k += 1; k - 1 })).collect();
        d.remapear(&indice);
        doc.campos.retain(|c| !(c.dono == id && c.campo == "caminhos"));
        doc.set_dados_campo(d);
    }
    if linha.itens.len() > 1 {
        let mut d = DadosCampo::novo(novo_id, "caminhos");
        d.unir(&(0..linha.itens.len()).collect::<Vec<_>>());
        doc.set_dados_campo(d);
    }
    if doc.esta_fora_do_gerador(id) {
        doc.soltos_do_gerador.push(novo_id);
    }
    if let Some(t) = doc.transparencias.iter().find(|x| x.0 == id).map(|x| x.1) {
        doc.transparencias.push((novo_id, t));
    }
    remapear_chaves(doc, &|k, p| (k.owner == id && e_do_solto(&solidos, &soltos, k, p)).then_some(novo_id));
    preservar_cantos(doc, &antes, &novo);
    Ok(novo_id)
}

/// Leva todas as linhas do membro `origem` para dentro de `destino`: elas passam a ter a
/// configuração do coletor e o comando de origem deixa de existir.
pub fn incorporar(doc: &mut Document, origem: Id, destino: Id) -> Result<(), Recusa> {
    if origem == destino {
        return Err(Recusa::NaoEMembro);
    }
    let o = membro(doc, origem).ok_or(Recusa::NaoEMembro)?.clone();
    let d = membro(doc, destino).ok_or(Recusa::NaoEMembro)?.clone();
    let (po, pd) = (doc.feature_index(origem).ok_or(Recusa::NaoEMembro)?, doc.feature_index(destino).ok_or(Recusa::NaoEMembro)?);
    if doc.features[po].target != doc.features[pd].target {
        return Err(Recusa::OutroCorpo);
    }
    // as entradas da linha precisam vir antes do coletor; quem usa a linha precisa vir depois dele
    for x in Document::refs_of(&doc.features[po].kind) {
        if doc.feature_index(x).is_some_and(|i| i > pd && !doc.is_free(&doc.features[i])) {
            return Err(Recusa::Ordem(doc.name_of(x)));
        }
    }
    for f in doc.features.iter().take(pd) {
        let ancorado = f.ancoras.iter().any(|a| matches!(a.chave, ChaveAncora::PontaMembro { membro, .. } if membro == origem));
        if f.id != origem && (ancorado || Document::refs_of(&f.kind).contains(&origem)) && !matches!(f.kind, FeatureKind::StructMember(_)) {
            return Err(Recusa::Ordem(f.name.clone()));
        }
    }
    let base = quantos_trechos(doc, destino);
    let novo = |t: Trecho| -> Trecho { if t.0 == origem { (destino, base + t.1) } else { t } };
    let n = d.paths.len();

    // junções do campo "caminhos": as da origem entram deslocadas
    let juncoes_origem = doc.dados_campo(origem, "caminhos").map(|c| c.juncoes.clone()).unwrap_or_default();
    if !juncoes_origem.is_empty() {
        let mut c = doc.dados_campo(destino, "caminhos").cloned().unwrap_or_else(|| DadosCampo::novo(destino, "caminhos"));
        c.juncoes.extend(juncoes_origem.into_iter().map(|g| g.into_iter().map(|i| i + n).collect::<Vec<_>>()));
        doc.set_dados_campo(c);
    }

    remapear_trechos(doc, &novo);
    if let Some(m) = membro_mut(doc, destino) {
        m.paths.extend(o.paths);
        if !matches!(m.kind, SectionKind::TuboRedondo | SectionKind::TuboQuadrado | SectionKind::TuboRetangular) {
            limpar_dobra(m);
        }
    }
    remapear_chaves(doc, &|k, _| (k.owner == origem).then_some(destino));
    doc.delete(origem, false);
    Ok(())
}

fn limpar_dobra(m: &mut StructMember) {
    m.tube_bend = None;
    for j in m.joints.iter_mut().filter(|j| j.mode == CornerMode::Dobra) {
        j.mode = CornerMode::MeiaEsquadria;
        j.bend = None;
    }
}

/// Troca o perfil do membro (coletor ou não): família, tipo, medida e **todas** as cotas da nova
/// seção. Nenhuma cota da seção anterior sobra; o que só vale em tubo sai quando a seção não é tubo.
pub fn aplicar_perfil(m: &mut StructMember, f: &structural::Family, i: usize) {
    m.family = f.name.clone();
    m.kind = f.kind;
    let n = structural::dim_names(f.kind).len();
    match f.sizes.get(i).or_else(|| f.sizes.first()) {
        Some((nome, d)) => {
            m.designation = nome.clone();
            m.dims = d.iter().map(|v| format!("{v}")).collect();
        }
        None => {
            m.designation = String::new();
            m.dims = vec!["1".into(); n];
        }
    }
    if !matches!(m.kind, SectionKind::TuboRedondo | SectionKind::TuboQuadrado | SectionKind::TuboRetangular) {
        limpar_dobra(m);
    }
}

/// Multiedição: o mesmo perfil em todos os membros de `ids`. Devolve quantos mudaram.
pub fn aplicar_perfil_em(doc: &mut Document, ids: &[Id], f: &structural::Family, i: usize) -> usize {
    let mut n = 0;
    for id in ids {
        if let Some(m) = membro_mut(doc, *id) {
            aplicar_perfil(m, f, i);
            n += 1;
        }
    }
    n
}

/// Multiedição: o que muda em vários membros de uma vez. O que ficar vazio não é tocado.
#[derive(Clone, Default)]
pub struct Edicao {
    /// família e índice do tamanho
    pub perfil: Option<(structural::Family, usize)>,
    pub angulo: Option<String>,
    pub espelhar: Option<bool>,
    pub ancora: Option<u8>,
    pub canto: Option<CornerMode>,
    pub folga: Option<String>,
    pub corte: Option<FitCut>,
    pub parede: Option<FitWall>,
    pub face: Option<FitFace>,
    pub rasgo: Option<FitSlot>,
    pub ordem: Option<u8>,
}

impl Edicao {
    pub fn vazia(&self) -> bool {
        self.perfil.is_none() && self.angulo.is_none() && self.espelhar.is_none() && self.ancora.is_none() && self.canto.is_none() && self.folga.is_none() && !self.muda_o_encaixe()
    }

    pub fn muda_o_encaixe(&self) -> bool {
        self.corte.is_some() || self.parede.is_some() || self.face.is_some() || self.rasgo.is_some() || self.ordem.is_some()
    }

    /// Só os campos de encaixe.
    pub fn encaixe_em(&self, fit: &mut FitOptions) {
        fit.cut = self.corte.unwrap_or(fit.cut);
        fit.wall = self.parede.unwrap_or(fit.wall);
        fit.face = self.face.unwrap_or(fit.face);
        fit.slot = self.rasgo.unwrap_or(fit.slot);
        fit.ordem = self.ordem.unwrap_or(fit.ordem);
    }

    fn aplicar(&self, m: &mut StructMember) {
        if let Some((f, i)) = &self.perfil {
            aplicar_perfil(m, f, *i);
        }
        if let Some(a) = &self.angulo {
            m.angle = a.clone();
        }
        m.mirror = self.espelhar.unwrap_or(m.mirror);
        m.anchor = self.ancora.unwrap_or(m.anchor);
        m.corner = self.canto.unwrap_or(m.corner);
        if let Some(g) = &self.folga {
            m.gap = g.clone();
        }
        self.encaixe_em(&mut m.fit);
    }
}

/// Aplica a edição em todos os membros de `ids`. Os cantos com regra própria continuam com a deles.
/// Devolve quantos membros mudaram.
pub fn editar_em(doc: &mut Document, ids: &[Id], e: &Edicao) -> usize {
    let mut n = 0;
    for id in ids {
        if let Some(m) = membro_mut(doc, *id) {
            e.aplicar(m);
            n += 1;
        }
    }
    n
}

/// Contorno (arestas, no mundo) dos sólidos dos trechos escolhidos, para o destaque no 3D.
pub fn contornos(doc: &Document, escolhidos: &[(Id, usize)]) -> Vec<Vec<[f64; 3]>> {
    let mut alvo: Vec<Trecho> = vec![];
    for (id, item) in escolhidos {
        if let Ok(ls) = linhas(doc, *id) {
            alvo.extend(ls.iter().filter(|l| l.itens.contains(item)).flat_map(|l| l.trechos.iter().map(|t| (*id, *t))));
        }
    }
    let mut out = vec![];
    for s in structural_members(doc).iter().filter(|s| s.kind == StructItem::Member && alvo.contains(&(s.feature, s.index))) {
        let Ok(mesh) = s.shape.mesh(0.5) else { continue };
        let (o, x, y, z) = (s.frame.origin, s.frame.x, s.frame.y(), s.frame.normal);
        for seg in mesh.edges.chunks_exact(6) {
            let w = |p: &[f32]| [0, 1, 2].map(|i| o[i] + x[i] * p[0] as f64 + y[i] * p[1] as f64 + z[i] * p[2] as f64);
            out.push(vec![w(&seg[..3]), w(&seg[3..])]);
        }
    }
    out
}
