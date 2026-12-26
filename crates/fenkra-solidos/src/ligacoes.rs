// SPDX-License-Identifier: LGPL-2.1-or-later
//! B628: ligações prontas da estrutura. A ligação é um comando só (`FeatureKind::StructLigacao`),
//! preso ao membro e à ponta. O recálculo refaz o plano (`st_lig_plano`), fura os membros, cria as
//! chapas, põe os fixadores da biblioteca, deposita os cordões (`st_solda`) e apara a viga que
//! precisa de espaço. API usada pela interface, pela linha de comando e pelo MCP: [`criar`],
//! [`projetar`], [`pontas`] e [`juntas_com_ligacao`].

use super::st_lig_plano::{self as plano, Aperto, Forma, Furo, Plano, Ponta};
use super::*;

pub use super::st_lig_plano::DOBRADICAS;

/// O que o painel mostra de uma ligação.
#[derive(Clone, Debug, Default)]
pub struct Resumo {
    pub adotado: Vec<String>,
    pub avisos: Vec<String>,
    pub contas: Vec<String>,
    pub utilizacao: Option<f64>,
    pub parafusos: usize,
    pub chumbadores: usize,
}

/// Uma ponta de membro que pode receber ligação.
#[derive(Clone, Debug)]
pub struct PontaDisponivel {
    pub ponta: PontaRef,
    /// "Membro 2 · W200x15 · fim"
    pub nome: String,
    pub posicao: [f64; 3],
}

fn contexto(doc: &Document) -> Result<Ctx<'_>, String> {
    let vars = doc.eval_params().map_err(|e| format!("{e:?}"))?;
    let mut cx = Ctx {
        doc,
        vars,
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
    };
    // o caminho do membro sai do sketch: sem calculá-los, a ligação dizia que o sketch estava inativo.
    // Só se algum depender de um corpo a peça inteira é calculada.
    let todos = || doc.active_features().map(|(_, f)| f);
    let mut falhou = false;
    for f in todos().filter(|f| matches!(f.kind, FeatureKind::Sketch(_))) {
        falhou |= cx.run(f).is_err();
    }
    if falhou {
        for f in todos() {
            let _ = cx.run(f);
        }
    }
    Ok(cx)
}

fn ativas(doc: &Document) -> impl Iterator<Item = (Id, &Ligacao)> {
    doc.active_features().filter_map(|(_, f)| match &f.kind {
        FeatureKind::StructLigacao(l) => Some((f.id, l)),
        _ => None,
    })
}

/// Ligações do documento e as pontas que elas já ocupam. Quem solda membro com membro deve pular
/// essas juntas (na dobradiça o que vale é o par de membros).
pub fn juntas_com_ligacao(doc: &Document) -> Vec<(Id, PontaRef, Option<PontaRef>)> {
    ativas(doc).map(|(id, l)| (id, l.a, l.b)).collect()
}

/// Todas as pontas de membros da peça.
pub fn pontas(doc: &Document) -> Vec<PontaDisponivel> {
    let Ok(cx) = contexto(doc) else { return vec![] };
    let mut out = vec![];
    for (_, f) in doc.active_features() {
        let FeatureKind::StructMember(m) = &f.kind else { continue };
        let Ok(gs) = cx.members_brutos(f.id, m) else { continue };
        for (i, g) in gs.iter().enumerate() {
            for (fim, p) in [(false, g.start), (true, g.end)] {
                let trecho = if gs.len() > 1 { format!(" · trecho {}", i + 1) } else { String::new() };
                let nome = format!("{} · {}{trecho} · {}", f.name, m.designation, if fim { "fim" } else { "início" });
                out.push(PontaDisponivel { ponta: PontaRef { membro: f.id, trecho: i as u32, fim }, nome, posicao: p });
            }
        }
    }
    out
}

/// A ponta mais perto de um ponto (clique no 3D).
pub fn ponta_mais_perto(doc: &Document, p: [f64; 3]) -> Option<PontaRef> {
    pontas(doc).into_iter().min_by(|a, b| geo3d::dist(a.posicao, p).total_cmp(&geo3d::dist(b.posicao, p))).map(|x| x.ponta)
}

/// Calcula a ligação sem mexer no documento: o que será criado, avisos e pré-dimensionamento.
pub fn projetar(doc: &Document, l: &Ligacao) -> Result<Resumo, String> {
    let p = contexto(doc)?.plano_da_ligacao(l)?;
    Ok(Resumo { parafusos: p.apertos.len(), chumbadores: p.chumbadores.len(), adotado: p.adotado, avisos: p.avisos, contas: p.contas, utilizacao: p.utilizacao })
}

/// Cria a ligação no coletor do membro principal. Falha, sem mexer no documento, se o plano falhar.
pub fn criar(doc: &mut Document, l: Ligacao) -> Result<Id, String> {
    projetar(doc, &l)?;
    let alvo = doc.feature(l.a.membro).map(|f| f.target).ok_or("o membro da ligação não existe")?;
    let id = doc.add_feature(FeatureKind::StructLigacao(l));
    if let Some(f) = doc.feature_mut(id) {
        f.target = alvo;
    }
    Ok(id)
}

/// Comandos de ligação que mexem no comando `membro` (entram na assinatura do cache dele).
pub(super) fn que_tocam(doc: &Document, membro: Id) -> Vec<&Feature> {
    doc.features.iter().filter(|f| matches!(&f.kind, FeatureKind::StructLigacao(l) if l.a.membro == membro || l.b.is_some_and(|b| b.membro == membro))).collect()
}

fn cilindro(base: V3, eixo: V3, d: f64, comp: f64) -> Result<Shape, String> {
    let k = |e: KernelError| e.0;
    let fr = Frame { origin: base, x: geo3d::any_perp(eixo), normal: eixo };
    Shape::face(&fr, &[vec![fenkra_kernel::Seg2::Circle([0., 0.], d / 2.)]]).map_err(k)?.extrude(eixo, comp, 0.).map_err(k)
}

fn furadeira(furos: &[Furo]) -> Result<Shape, String> {
    let mut t = Shape::empty();
    for f in furos {
        let c = cilindro(f.p, f.eixo, f.d, f.comp)?;
        t = if t.is_null() { c } else { t.compound(&c) };
    }
    Ok(t)
}

fn forma(f: &Forma) -> Result<Shape, String> {
    let k = |e: KernelError| e.0;
    match f {
        Forma::Prisma { pts, v } => Shape::poly_prism(pts, *v).map_err(k),
        Forma::Tubo { base, eixo, d, d_int, comp } => {
            let fora = cilindro(*base, *eixo, *d, *comp)?;
            if *d_int <= 0. {
                return Ok(fora);
            }
            fora.boolean(&cilindro(geo3d::sub(*base, *eixo), *eixo, *d_int, comp + 2.)?, Bool::Cut).map_err(k)
        }
    }
}

fn referencial(f: &Forma) -> Frame {
    match f {
        Forma::Prisma { pts, v } => {
            let normal = geo3d::unit(*v).unwrap_or([0., 0., 1.]);
            let x = geo3d::unit(geo3d::sub(pts[1], pts[0])).unwrap_or(geo3d::any_perp(normal));
            Frame { origin: pts[0], x, normal }
        }
        Forma::Tubo { base, eixo, .. } => Frame { origin: *base, x: geo3d::any_perp(*eixo), normal: *eixo },
    }
}

thread_local! {
    /// sólidos da biblioteca já calculados: (família, tamanho, comprimento em décimos)
    static FIXADORES: RefCell<HashMap<(String, String, i64), Shape>> = RefCell::new(HashMap::new());
}

/// Sólido de um fixador da biblioteca, no referencial dele (apoio em z = 0, corpo para −Z).
fn da_biblioteca(familia: &str, tamanho: &str, comp: Option<f64>) -> Result<Shape, String> {
    let chave = (familia.to_string(), tamanho.to_string(), comp.map_or(0, |c| (c * 10.).round() as i64));
    if let Some(s) = FIXADORES.with(|m| m.borrow().get(&chave).cloned()) {
        return Ok(s);
    }
    let doc = fixadores::fixador_documento(familia, tamanho, comp)?;
    // o documento da biblioteca não tem estrutura: calculá-lo aqui não entra nas listas
    let s = final_shape(&doc).ok_or_else(|| format!("a biblioteca não gerou {familia} {tamanho}"))?;
    FIXADORES.with(|m| m.borrow_mut().insert(chave, s.clone()));
    Ok(s)
}

/// Leva um fixador da biblioteca para `p`, com o +Z dele no sentido `n`.
fn posto(s: &Shape, p: V3, n: V3) -> Result<(Shape, Frame), String> {
    let k = |e: KernelError| e.0;
    let z = [0., 0., 1.];
    let cos = geo3d::dot(z, n).clamp(-1., 1.);
    let girado = if cos > 1. - 1e-9 {
        s.clone()
    } else {
        let eixo = geo3d::unit(fenkra_kernel::cross(z, n)).unwrap_or([1., 0., 0.]);
        s.transformed(Xform::Rotate([0.; 3], eixo, cos.acos().to_degrees())).map_err(k)?
    };
    let x = geo3d::any_perp(n);
    Ok((girado.transformed(Xform::Translate(p)).map_err(k)?, Frame { origin: p, x, normal: n }))
}

/// O plano de uma ligação, para quem confere com os esforços do pórtico (B631).
pub(crate) fn plano_de(doc: &Document, l: &Ligacao) -> Result<Plano, String> {
    contexto(doc)?.plano_da_ligacao(l)
}

impl Ctx<'_> {
    pub(super) fn ponta_da_ligacao(&self, r: PontaRef) -> Result<Ponta, String> {
        let f = self.doc.feature(r.membro).ok_or("o membro da ligação não existe mais: escolha outro")?;
        let FeatureKind::StructMember(m) = &f.kind else { return Err("a ligação precisa de um membro estrutural".into()) };
        let g = self.members_brutos(r.membro, m)?.into_iter().nth(r.trecho as usize).ok_or("o trecho do membro não existe mais")?;
        if !g.straight {
            return Err("a ligação precisa de um membro reto".into());
        }
        let d: Vec<f64> = m.dims.iter().map(|e| ev(e, &self.vars, "cota da seção")).collect::<Result<_, _>>()?;
        use SectionKind::*;
        let (tw, tf) = match m.kind {
            PerfilI | PerfilU | PerfilT => (d[2], d[3]),
            _ => (structural::wall(m.kind, &d), structural::wall(m.kind, &d)),
        };
        Ok(Ponta { g, kind: m.kind, tw, tf, fim: r.fim })
    }

    fn plano_da_ligacao(&self, l: &Ligacao) -> Result<Plano, String> {
        let a = self.ponta_da_ligacao(l.a)?;
        let b = match l.b.filter(|_| l.tipo.precisa_de_dois()) {
            Some(r) if r.membro == l.a.membro && r.trecho == l.a.trecho => return Err("escolha dois membros diferentes".into()),
            Some(r) => Some(self.ponta_da_ligacao(r)?),
            None => None,
        };
        plano::planejar(l, &self.vars, &a, b.as_ref())
    }

    /// Recua a ponta das vigas que as ligações do documento pedem (placa de topo e cantoneira).
    pub(super) fn aparar_para_ligacoes(&self, id: Id, geo: &mut [MemberGeom]) {
        for (_, l) in ativas(self.doc) {
            if !matches!(l.tipo, TipoLigacao::PlacaDeTopo | TipoLigacao::Cantoneira | TipoLigacao::Emenda) {
                continue;
            }
            let Some(rb) = l.b else { continue };
            if l.a.membro != id && rb.membro != id {
                continue;
            }
            // um erro aqui é informado pelo próprio comando da ligação
            let (Ok(a), Ok(b)) = (self.ponta_da_ligacao(l.a), self.ponta_da_ligacao(rb)) else { continue };
            let Ok(Some(t)) = plano::recuo_da_viga(l, &self.vars, &a, Some(&b)) else { continue };
            let Ok(meio) = plano::encontro(&a, &b) else { continue };
            let alinhadas = plano::face_do_apoio(&a, &b).is_none();
            for (r, q, sentido, vale) in [(l.a, &a, 1., true), (rb, &b, -1., alinhadas && l.tipo != TipoLigacao::Cantoneira)] {
                if r.membro != id || !vale {
                    continue;
                }
                let Some(g) = geo.get_mut(r.trecho as usize) else { continue };
                let alvo = geo3d::sub(meio, geo3d::mul(a.fora(), sentido * t));
                let novo = geo3d::add(q.guia(), geo3d::mul(q.fora(), geo3d::dot(geo3d::sub(alvo, q.guia()), q.fora())));
                let outro = if r.fim { g.start } else { g.end };
                if geo3d::dot(geo3d::sub(novo, outro), q.fora()) <= 1. {
                    continue;
                }
                if r.fim {
                    g.end = novo;
                    g.ext.1 = 0.;
                    if let Some(p) = g.pts.last_mut() {
                        *p = novo;
                    }
                } else {
                    g.start = novo;
                    g.ext.0 = 0.;
                    if let Some(p) = g.pts.first_mut() {
                        *p = novo;
                    }
                }
            }
        }
    }

    pub(super) fn struct_ligacao(&mut self, f: &Feature, l: &Ligacao) -> Result<Option<String>, String> {
        let p = self.plano_da_ligacao(l)?;
        for r in [Some(l.a), l.b.filter(|_| l.tipo.precisa_de_dois())].into_iter().flatten() {
            if self.doc.feature(r.membro).map(|m| m.target) != Some(f.target) {
                return Err("os membros da ligação precisam estar no mesmo corpo que ela".into());
            }
        }
        if self.body_owned(f.target).is_none() {
            return Err("não há corpo para receber a ligação".into());
        }
        if !p.furos.is_empty() {
            let todos: Vec<Furo> = p.furos.iter().map(|x| x.2).collect();
            self.apply(f.target, furadeira(&todos)?, BoolOp::Cut, f.id)?;
            furar_nas_listas(&p.furos)?;
        }
        let mut n = 0;
        for peca in &p.pecas {
            let k = |e: KernelError| e.0;
            let formas = peca.formas.iter().map(forma).collect::<Result<Vec<_>, _>>()?;
            let mut s = Shape::unir(&formas).map_err(k)?;
            if !peca.furos.is_empty() {
                s = s.boolean(&furadeira(&peca.furos)?, Bool::Cut).map_err(k)?;
            }
            let tipo = if peca.fixador { StructItem::Fixador } else { StructItem::Plate };
            log_struct(f, n, tipo, &peca.nome, peca.nome.clone(), 0., referencial(&peca.formas[0]), &s, "");
            n += 1;
            self.add_separate(f, s);
        }
        for a in &p.apertos {
            self.apertar_no_corpo(f, a, &mut n)?;
        }
        for c in &p.chumbadores {
            let m = plano::medidas(&c.tamanho)?;
            let topo = geo3d::add(c.pos, geo3d::mul(c.eixo, c.saliencia));
            let desce = geo3d::mul(c.eixo, -1.);
            let barra = cilindro(topo, desce, m.d, c.comprimento)?;
            let nome = format!("Chumbador {} x {:.0}", c.tamanho, c.comprimento);
            log_struct(f, n, StructItem::Fixador, &nome, nome.clone(), 0., Frame { origin: topo, x: geo3d::any_perp(desce), normal: desce }, &barra, "");
            self.add_separate(f, barra);
            n += 1;
            let arruela = da_biblioteca("iso7089", &c.tamanho, None)?;
            let porca = da_biblioteca("iso4032", &c.tamanho, None)?;
            let apoio = geo3d::add(c.pos, geo3d::mul(c.eixo, m.arruela_h));
            self.fixador_no_corpo(f, &format!("Arruela ISO 7089 {}", c.tamanho), &arruela, apoio, c.eixo, &mut n)?;
            // a porca gerada ocupa [−m, 0]: o apoio dela é a face de cima
            self.fixador_no_corpo(f, &format!("Porca ISO 4032 {}", c.tamanho), &porca, geo3d::add(apoio, geo3d::mul(c.eixo, m.porca)), c.eixo, &mut n)?;
        }
        if !p.cordoes.is_empty() {
            self.cordoes_prontos(f, &p.cordoes, &mut n)?;
        }
        let mut avisos = p.avisos.clone();
        if let Some(u) = p.utilizacao.filter(|u| *u > 1.) {
            avisos.push(format!("o pré-dimensionamento passou do limite ({:.0} %)", u * 100.));
        }
        Ok((!avisos.is_empty()).then(|| avisos.join("; ")))
    }

    fn fixador_no_corpo(&mut self, f: &Feature, nome: &str, s: &Shape, p: V3, n: V3, seq: &mut usize) -> Result<(), String> {
        let (posta, fr) = posto(s, p, n)?;
        log_struct(f, *seq, StructItem::Fixador, nome, nome.to_string(), 0., fr, &posta, "");
        *seq += 1;
        self.add_separate(f, posta);
        Ok(())
    }

    fn apertar_no_corpo(&mut self, f: &Feature, a: &Aperto, seq: &mut usize) -> Result<(), String> {
        let m = plano::medidas(&a.tamanho)?;
        let parafuso = da_biblioteca(a.familia, &a.tamanho, Some(a.comprimento))?;
        let arruela = da_biblioteca("iso7089", &a.tamanho, None)?;
        let porca = da_biblioteca("iso4032", &a.tamanho, None)?;
        let sob_cabeca = geo3d::add(a.pos, geo3d::mul(a.eixo, m.arruela_h));
        let atras = geo3d::sub(a.pos, geo3d::mul(a.eixo, a.pega));
        let norma = biblioteca::familia(a.familia).map(|x| x.norma.split(" (").next().unwrap_or("").to_string()).unwrap_or_default();
        self.fixador_no_corpo(f, &format!("Parafuso {norma} {} x {:.0} 8.8", a.tamanho, a.comprimento), &parafuso, sob_cabeca, a.eixo, seq)?;
        self.fixador_no_corpo(f, &format!("Arruela ISO 7089 {}", a.tamanho), &arruela, sob_cabeca, a.eixo, seq)?;
        self.fixador_no_corpo(f, &format!("Arruela ISO 7089 {}", a.tamanho), &arruela, atras, a.eixo, seq)?;
        self.fixador_no_corpo(f, &format!("Porca ISO 4032 {}", a.tamanho), &porca, geo3d::sub(atras, geo3d::mul(a.eixo, m.arruela_h)), a.eixo, seq)
    }
}

/// Fura também os sólidos dos membros guardados para as listas, desenhos e CNC.
fn furar_nas_listas(furos: &[(Id, usize, Furo)]) -> Result<(), String> {
    if !logging_members() {
        return Ok(());
    }
    let mut alvos: Vec<(Id, usize)> = furos.iter().map(|x| (x.0, x.1)).collect();
    alvos.sort_by_key(|x| (x.0 .0, x.1));
    alvos.dedup();
    for alvo in alvos {
        let fs: Vec<Furo> = furos.iter().filter(|x| (x.0, x.1) == alvo).map(|x| x.2).collect();
        let tool = furadeira(&fs)?;
        MEMBER_LOG.with(|l| -> Result<(), String> {
            let mut l = l.borrow_mut();
            let Some(v) = l.as_mut() else { return Ok(()) };
            for it in v.iter_mut().filter(|it| it.kind == StructItem::Member && (it.feature, it.index) == alvo) {
                let local = to_local(&tool, &it.frame)?;
                it.shape = it.shape.boolean(&local, Bool::Cut).map_err(|e| e.0)?;
                it.signature.volume = it.shape.mass().volume.round() as i64;
            }
            Ok(())
        })?;
    }
    Ok(())
}

/// Centros dos chumbadores de uma placa de base, na face da chapa (cotas do desenho, B614).
pub fn chumbadores(doc: &Document, id: Id) -> Result<Vec<[f64; 3]>, String> {
    let Some(FeatureKind::StructLigacao(l)) = doc.feature(id).map(|f| &f.kind) else { return Err("não é uma ligação".into()) };
    Ok(contexto(doc)?.plano_da_ligacao(l)?.chumbadores.iter().map(|c| c.pos).collect())
}
