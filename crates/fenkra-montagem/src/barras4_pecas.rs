// SPDX-License-Identifier: LGPL-2.1-or-later
//! Peças e montagem de um mecanismo de barras (B674): as medidas de [`crate::barras4`] viram peças com
//! olhais, furos e pinos, prontas para simular.
//!
//! No plano, cada barra fica numa camada e cada pino só ocupa a camada da barra dele e a vizinha: nada
//! se atravessa, em qualquer posição. A base é um "C": uma chapa embaixo, outra em cima e a coluna que
//! as une fora do alcance das barras. Com eixos cruzados não há camadas; os lados de cada pino, a
//! distância até a rótula e o caminho da base saem de uma conferência de distâncias na volta inteira.
//!
//! As juntas deixam o mecanismo isostático: quatro revoluções paralelas teriam três apoios sobrando, e a
//! divisão das reações entre eles não seria única.

use crate::barras4::{de_lado, medida, Cinco, Medida, Quatro, Sorteio};
use crate::kin::{Faixa, JFrame, JRef, JointKind};
use crate::{cross, dot, norm, rotvec, sub, unit, Assembly, NodeKind, Placement, V3};
use fenkra_core::sketch::{Curve, Kind};
use fenkra_core::*;
use std::f64::consts::{PI, TAU};

/// Vão livre entre duas camadas, em mm.
const VAO: f64 = 1.;
/// Folga mínima entre peças que se cruzam no mecanismo de eixos cruzados, em mm.
const MARGEM: f64 = 1.;
/// Posições conferidas numa volta.
const POSICOES: usize = 72;

#[derive(Clone, Debug, PartialEq)]
pub struct Medidas {
    pub largura: f64,
    pub espessura: f64,
    pub pino: f64,
    /// diferença entre o diâmetro do furo e o do pino
    pub folga: f64,
    pub material: String,
    /// de pé: o plano do mecanismo é o XZ do mundo, e o peso age nele
    pub em_pe: bool,
}

impl Medidas {
    /// Padrão pelo tamanho das barras (mm).
    pub fn para(barras: &[f64]) -> Medidas {
        let media = barras.iter().sum::<f64>() / barras.len().max(1) as f64;
        let menor = barras.iter().copied().fold(f64::MAX, f64::min);
        let meio = |x: f64| (x * 2.).round() / 2.;
        let largura = meio((0.2 * media).min(0.7 * menor)).max(1.);
        Medidas { largura, espessura: meio(0.35 * largura).max(3.), pino: meio(largura / 2.).max(0.5), folga: 0.2, material: "Aço 1020".into(), em_pe: true }
    }
}

/// O que criar. `barras`: manivela, acoplador, balancim e base; ou manivela 1, barra 1, barra 2,
/// manivela 2 e base.
#[derive(Clone, Debug, PartialEq)]
pub struct Receita {
    pub nome: String,
    pub barras: Vec<f64>,
    /// ângulo entre os eixos (rad) e quanto cada barra anda sobre o próprio eixo (mm); só em quatro barras
    pub torcao: f64,
    pub s2: f64,
    pub s4: f64,
    pub ramo: bool,
    /// ângulo de cada manivela na posição de montagem (rad); `None` escolhe
    pub inicio: [Option<f64>; 2],
    pub medidas: Medidas,
    /// começo do nome dos arquivos
    pub prefixo: String,
}

pub struct Feito {
    /// arquivo, relativo à pasta da montagem, e a peça
    pub pecas: Vec<(String, Document)>,
    pub asm: Assembly,
    /// nome curto de cada componente e de cada junta, para quem usa por texto
    pub componentes: Vec<(&'static str, Id)>,
    pub juntas: Vec<(&'static str, Id)>,
    /// ângulo das manivelas na posição de montagem (rad): o zero do giro das juntas
    pub inicio: [f64; 2],
    /// graus de liberdade esperados, contando o giro da biela em torno dela mesma nos eixos cruzados
    pub graus: usize,
}

impl Receita {
    pub fn quatro(&self) -> Option<Quatro> {
        let l: [f64; 4] = self.barras.clone().try_into().ok()?;
        Some(Quatro::espacial(l, self.torcao, self.s2, self.s4))
    }
    pub fn cinco(&self) -> Option<Cinco> {
        self.barras.clone().try_into().ok().map(Cinco)
    }
}

fn soma(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn vezes(a: V3, k: f64) -> V3 {
    a.map(|x| x * k)
}
fn passo_em(a: V3, u: V3, k: f64) -> V3 {
    soma(a, vezes(u, k))
}

/// Curso da saída (graus) de `n` mecanismos em que cada barra sai da fábrica com uma diferença de até `tol`.
#[allow(clippy::too_many_arguments)]
pub fn curso_fabricado(l: [f64; 4], torcao: f64, s2: f64, s4: f64, ramo: bool, tol: f64, n: usize, semente: u64) -> Medida {
    let mut s = Sorteio::novo(semente);
    let v: Vec<f64> = (0..n).map(|_| Quatro::espacial(l.map(|x| (x + s.entre(-tol, tol)).max(1e-6)), torcao, s2, s4).volta(ramo, 180).curso.to_degrees()).collect();
    medida(&v)
}

// ------------------------------------------------------------------ peças

struct Peca(Document);

impl Peca {
    fn nova(nome: &str, material: &str, params: &[(&str, f64)]) -> Result<Peca, String> {
        let mut d = Document::new(nome);
        d.props.description = nome.into();
        d.props.material = material.into();
        for (n, v) in params {
            d.add_param(n, &((v * 1e6).round() / 1e6).to_string(), Unit::Comprimento).map_err(|e| e.to_string())?;
        }
        Ok(Peca(d))
    }
    fn guardar(&mut self, id: Id, nome: &str) -> PlaneRef {
        if let Some(r) = self.0.references.iter_mut().find(|r| r.id == id) {
            r.name = nome.into();
            r.visible = false;
        }
        PlaneRef::Datum(id)
    }
    fn plano(&mut self, nome: &str, base: OriginPlane, desvio: &str) -> PlaneRef {
        let id = self.0.add_offset_plane(PlaneRef::Origin(base), desvio);
        self.guardar(id, nome)
    }
    fn plano_fixo(&mut self, nome: &str, o: V3, x: V3, n: V3) -> PlaneRef {
        let id = self.0.add_face_plane(o, x, n, None);
        self.guardar(id, nome)
    }
    fn comando(&mut self, nome: &str, k: FeatureKind) -> Id {
        let id = self.0.add_feature(k);
        if let Some(f) = self.0.features.iter_mut().find(|f| f.id == id) {
            f.name = nome.into();
        }
        id
    }
    fn prim(&mut self, nome: &str, kind: PrimKind, plane: PlaneRef, a: &str, b: &str, op: BoolOp) {
        self.comando(nome, FeatureKind::Primitive(Primitive { kind, plane, a: a.into(), b: b.into(), c: "0".into(), d: "0".into(), op }));
    }
    fn extrudar(&mut self, nome: &str, plano: PlaneRef, data: SketchData, altura: &str, op: BoolOp) {
        let sketch = self.comando(&format!("Esboco_{nome}"), FeatureKind::Sketch(Sketch { plane: plano, data }));
        self.comando(nome, FeatureKind::Extrude(Extrude { sketch, op, extent: Extent::Symmetric(altura.into()), reverse: false, taper: "0".into(), thin: None, thin_side: 0, dir: None, ends: Default::default() }));
    }
    /// Discos de mesmo diâmetro com centro sobre X: o primeiro na origem, os outros a uma cota dela.
    fn discos(&mut self, nome: &str, plano: PlaneRef, em: &[(f64, &str)], (raio, expr): (f64, &str), altura: &str, op: BoolOp) {
        let mut data = SketchData::default();
        let mut al = || self.0.alloc();
        let o = data.add_point(&mut al, 0., 0.);
        data.add_constraint(&mut al, Kind::Fixed(o));
        for (x, cota) in em {
            let c = if *x == 0. {
                o
            } else {
                let c = data.add_point(&mut al, *x, 0.);
                data.add_constraint(&mut al, Kind::HorizontalPts(o, c));
                data.add_constraint(&mut al, Kind::DistanceX(o, c, (*cota).into()));
                c
            };
            let k = data.add_curve(&mut al, Curve::Circle { c, r: raio }, false);
            data.add_constraint(&mut al, Kind::Radius(k, expr.into()));
        }
        self.extrudar(nome, plano, data, altura, op);
    }
}

/// Barra com um olhal em cada ponta, no comprimento de centro a centro; a espessura fica metade para cada
/// lado do plano XY.
fn barra(nome: &str, l: f64, m: &Medidas) -> Result<Document, String> {
    let mut p = Peca::nova(nome, &m.material, &[("comprimento", l), ("largura", m.largura), ("espessura", m.espessura), ("pino", m.pino), ("folga", m.folga)])?;
    let mut data = SketchData::default();
    {
        let mut al = || p.0.alloc();
        let (c1, c2, arco) = data.add_slot(&mut al, [0., 0.], [l, 0.], m.largura / 2.);
        data.add_constraint(&mut al, Kind::Fixed(c1));
        data.add_constraint(&mut al, Kind::HorizontalPts(c1, c2));
        data.add_constraint(&mut al, Kind::DistanceX(c1, c2, "comprimento".into()));
        data.add_constraint(&mut al, Kind::Radius(arco, "largura/2".into()));
    }
    let xy = PlaneRef::Origin(OriginPlane::XY);
    p.extrudar("Corpo", xy, data, "espessura", BoolOp::Add);
    p.discos("Furos", xy, &[(0., ""), (l, "comprimento")], ((m.pino + m.folga) / 2., "(pino + folga)/2"), "espessura + 1", BoolOp::Cut);
    Ok(p.0)
}

/// Pino liso com o centro na origem e o eixo em Z.
fn pino(nome: &str, l: f64, m: &Medidas) -> Result<Document, String> {
    let mut p = Peca::nova(nome, &m.material, &[("comprimento", l), ("pino", m.pino)])?;
    let base = p.plano("Ponta", OriginPlane::XY, "-comprimento/2");
    p.prim("Corpo", PrimKind::Cilindro, base, "pino/2", "comprimento", BoolOp::Add);
    Ok(p.0)
}

/// Pino com a esfera na origem; o corpo sobe em Z.
fn pino_esferico(nome: &str, l: f64, esfera: f64, m: &Medidas) -> Result<Document, String> {
    let mut p = Peca::nova(nome, &m.material, &[("comprimento", l), ("pino", m.pino), ("esfera", esfera)])?;
    let xy = PlaneRef::Origin(OriginPlane::XY);
    p.prim("Corpo", PrimKind::Cilindro, xy, "pino/2", "comprimento", BoolOp::Add);
    p.prim("Esfera", PrimKind::Esfera, xy, "esfera/2", "0", BoolOp::Add);
    Ok(p.0)
}

/// Base do mecanismo plano, em C. A chapa de baixo fica na camada zero, com o furo da manivela na origem.
fn base_em_c(d: f64, coluna: [f64; 2], altura: f64, m: &Medidas) -> Result<Document, String> {
    let [cx, cy] = coluna;
    let mut ps = vec![("base", d), ("altura", altura), ("largura", m.largura), ("espessura", m.espessura), ("pino", m.pino), ("folga", m.folga)];
    ps.extend([("coluna_x", cx.abs()), ("coluna_y", cy.abs())].into_iter().filter(|x| x.1 > 0.));
    let mut p = Peca::nova("Base", &m.material, &ps)?;
    let xy = PlaneRef::Origin(OriginPlane::XY);
    let chapa = |p: &mut Peca, x: f64| {
        let mut data = SketchData::default();
        let mut al = || p.0.alloc();
        let (c1, c2, arco) = data.add_slot(&mut al, [x, 0.], [cx, cy], m.largura / 2.);
        let o = if x == 0. {
            c1
        } else {
            let o = data.add_point(&mut al, 0., 0.);
            data.add_curve(&mut al, Curve::Line { a: o, b: c1 }, true);
            data.add_constraint(&mut al, Kind::HorizontalPts(o, c1));
            data.add_constraint(&mut al, Kind::DistanceX(o, c1, "base".into()));
            o
        };
        data.add_constraint(&mut al, Kind::Fixed(o));
        data.add_constraint(&mut al, if cx == 0. { Kind::VerticalPts(o, c2) } else { Kind::DistanceX(o, c2, "coluna_x".into()) });
        data.add_constraint(&mut al, if cy == 0. { Kind::HorizontalPts(o, c2) } else { Kind::DistanceY(o, c2, "coluna_y".into()) });
        data.add_constraint(&mut al, Kind::Radius(arco, "largura/2".into()));
        data
    };
    let data = chapa(&mut p, 0.);
    p.extrudar("Chapa_da_entrada", xy, data, "espessura", BoolOp::Add);
    // mais fina que as chapas e só até o meio delas: as faces não coincidem
    let mut coluna = SketchData::default();
    {
        let mut al = || p.0.alloc();
        let o = coluna.add_point(&mut al, 0., 0.);
        let c = coluna.add_point(&mut al, cx, cy);
        coluna.add_curve(&mut al, Curve::Line { a: o, b: c }, true);
        coluna.add_constraint(&mut al, Kind::Fixed(o));
        coluna.add_constraint(&mut al, if cx == 0. { Kind::VerticalPts(o, c) } else { Kind::DistanceX(o, c, "coluna_x".into()) });
        coluna.add_constraint(&mut al, if cy == 0. { Kind::HorizontalPts(o, c) } else { Kind::DistanceY(o, c, "coluna_y".into()) });
        let k = coluna.add_curve(&mut al, Curve::Circle { c, r: m.largura * 0.4 }, false);
        coluna.add_constraint(&mut al, Kind::Radius(k, "largura*0.4".into()));
    }
    let meio = p.plano("Meio", OriginPlane::XY, "altura/2");
    p.extrudar("Coluna", meio, coluna, "altura", BoolOp::Add);
    let topo = p.plano("Topo", OriginPlane::XY, "altura");
    let data = chapa(&mut p, d);
    p.extrudar("Chapa_da_saida", topo, data, "espessura", BoolOp::Add);
    let furo = ((m.pino + m.folga) / 2., "(pino + folga)/2");
    p.discos("Furo_da_entrada", xy, &[(0., "")], furo, "espessura + 1", BoolOp::Cut);
    p.discos("Furo_da_saida", topo, &[(d, "base")], furo, "espessura + 1", BoolOp::Cut);
    Ok(p.0)
}

// ------------------------------------------------------------------ montagem

struct Monte {
    asm: Assembly,
    mundo: Placement,
    material: String,
    pecas: Vec<(String, Document)>,
    componentes: Vec<(&'static str, Id)>,
    juntas: Vec<(&'static str, Id)>,
}

const CORES: [[u8; 3]; 5] = [[196, 98, 58], [92, 138, 170], [120, 156, 96], [176, 144, 72], [140, 110, 160]];

impl Monte {
    fn novo(r: &Receita) -> Monte {
        Monte { asm: Assembly::new(&r.nome), mundo: lugar(r.medidas.em_pe), material: r.medidas.material.clone(), pecas: vec![], componentes: vec![], juntas: vec![] }
    }
    fn peca(&mut self, prefixo: &str, arquivo: &str, d: Document) -> String {
        let a = format!("{prefixo}{arquivo}.fkp");
        self.pecas.push((a.clone(), d));
        a
    }
    /// `pl` é o lugar no sistema do mecanismo.
    fn por(&mut self, id: &'static str, nome: &str, arquivo: &str, pl: Placement, fixo: bool) -> Id {
        let lugar = self.mundo.then(&pl);
        let c = self.asm.add_component(nome, NodeKind::Part { path: arquivo.into() }, lugar, None);
        let cor = CORES.get(self.componentes.iter().filter(|x| !x.0.starts_with("pino")).count().wrapping_sub(1)).copied();
        if let Some(n) = self.asm.node_mut(c) {
            n.fixed = fixo;
            n.color = cor.filter(|_| !fixo && !id.starts_with("pino") && self.material.starts_with("Aço"));
        }
        self.componentes.push((id, c));
        c
    }
    /// Junta no ponto `o`, com o eixo `za` em A e `zb` em B, todos no sistema do mecanismo.
    fn juntar(&mut self, id: &'static str, nome: &str, kind: JointKind, (a, za): (Id, V3), (b, zb): (Id, V3), o: V3) -> Id {
        let o = self.mundo.point(o);
        let em = |c: Id, z: V3| {
            let p = self.asm.lugar(c).unwrap_or_default();
            JRef { comp: c, frame: JFrame::from_axis(p.to_local(o), p.dir_to_local(self.mundo.dir(z))) }
        };
        let (ra, rb) = (em(a, za), em(b, zb));
        let j = self.asm.add_joint(kind, ra, rb);
        if let Some(x) = self.asm.joints.iter_mut().find(|x| x.id == j) {
            x.name = nome.into();
        }
        self.juntas.push((id, j));
        j
    }
    fn pronto(self, inicio: [f64; 2], graus: usize) -> Feito {
        Feito { pecas: self.pecas, asm: self.asm, componentes: self.componentes, juntas: self.juntas, inicio, graus }
    }
}

/// Onde o sistema do mecanismo (manivela na origem, girando em Z) fica no mundo.
pub fn lugar(em_pe: bool) -> Placement {
    let mut p = Placement::default();
    if em_pe {
        p.rot = [[1., 0., 0.], [0., 0., 1.], [0., -1., 0.]];
    }
    p
}

/// Camada (mm, ao longo do eixo) da barra `i` do mecanismo plano: a base é a 0.
pub fn camada(m: &Medidas, i: usize) -> f64 {
    (m.espessura + VAO) * i as f64
}

/// Põe o mecanismo numa montagem que já existe, dentro de um grupo com o nome dele. `caminho` diz onde cada
/// peça vai ficar. Devolve o grupo e as juntas, com os nomes curtos do gerador.
pub fn inserir(asm: &mut Assembly, f: &Feito, caminho: impl Fn(&str) -> String) -> (Id, Vec<(&'static str, Id)>) {
    let grupo = asm.add_group(&f.asm.name, None);
    let mut novo = std::collections::HashMap::new();
    for n in &f.asm.nodes {
        let NodeKind::Part { path } = &n.kind else { continue };
        let id = asm.add_component(&n.name, NodeKind::Part { path: caminho(path) }, n.placement, Some(grupo));
        if let Some(x) = asm.node_mut(id) {
            (x.fixed, x.color) = (n.fixed, n.color);
        }
        novo.insert(n.id, id);
    }
    // cada pino anda preso à sua barra
    for g in &f.asm.rigid {
        let comps: Vec<Id> = g.comps.iter().filter_map(|c| novo.get(c).copied()).collect();
        if comps.len() > 1 {
            asm.add_rigid(comps);
        }
    }
    let mut juntas = vec![];
    for (curto, id) in &f.juntas {
        let Some(j) = f.asm.joints.iter().find(|j| j.id == *id) else { continue };
        let (Some(a), Some(b)) = (novo.get(&j.a.comp), novo.get(&j.b.comp)) else { continue };
        let n = asm.add_joint(j.kind.clone(), JRef { comp: *a, ..j.a }, JRef { comp: *b, ..j.b });
        if let Some(x) = asm.joints.iter_mut().find(|x| x.id == n) {
            x.name = j.name.clone();
            x.limites = j.limites;
        }
        juntas.push((*curto, n));
    }
    (grupo, juntas)
}

pub fn criar(r: &Receita) -> Result<Feito, String> {
    let n = r.barras.len();
    if n != 4 && n != 5 {
        return Err("o mecanismo tem 4 medidas (manivela, acoplador, balancim, base) ou 5 (manivela 1, barra 1, barra 2, manivela 2, base)".into());
    }
    if r.barras.iter().any(|x| !(x.is_finite() && *x > 0.)) {
        return Err("as medidas das barras são maiores que zero".into());
    }
    let m = &r.medidas;
    if ![m.largura, m.espessura, m.pino].iter().all(|x| x.is_finite() && *x > 0.) || !(m.folga >= 0. && m.folga.is_finite()) {
        return Err("largura, espessura e pino são maiores que zero, e a folga não é negativa".into());
    }
    if m.pino + m.folga > 0.75 * m.largura {
        return Err(format!("o furo de {:.1} mm deixa parede fina numa barra de {:.1} mm de largura: aumente `largura` ou diminua `pino`", m.pino + m.folga, m.largura));
    }
    let menor = r.barras[..n - 1].iter().copied().fold(f64::MAX, f64::min);
    if menor < 1.3 * (m.pino + m.folga) {
        return Err(format!("os dois furos não cabem na barra de {menor:.1} mm: diminua `pino`"));
    }
    if n == 4 && (r.torcao != 0. || r.s2 != r.s4) {
        cruzado(r)
    } else if n == 5 && (r.torcao != 0. || r.s2 != 0. || r.s4 != 0.) {
        Err("o de 5 barras é plano: tire torcao, s2 e s4".into())
    } else {
        plano(r)
    }
}

/// Primeiro ângulo em que o mecanismo fecha, ou o meio do trecho em que fecha quando não dá a volta.
fn comeco(q: &Quatro, ramo: bool, pedido: Option<f64>) -> Result<f64, String> {
    if let Some(a) = pedido {
        return q.em(a, ramo).map(|_| a).ok_or_else(|| format!("com a entrada em {:.1}° as barras não se alcançam", a.to_degrees()));
    }
    let n = 360;
    let fecha: Vec<bool> = q.curva(ramo, n).iter().map(Option::is_some).collect();
    if fecha.iter().all(|f| *f) {
        return Ok(0.);
    }
    // o maior trecho seguido, dando a volta no fim da lista
    let (mut melhor, mut atual) = ((0, 0), 0);
    for i in 0..2 * n {
        atual = if fecha[i % n] { atual + 1 } else { 0 };
        if atual > melhor.0 {
            melhor = (atual, i);
        }
    }
    if melhor.0 == 0 {
        return Err("com essas medidas as barras não se alcançam em posição nenhuma".into());
    }
    Ok((melhor.1 as f64 - (melhor.0 - 1) as f64 / 2.).rem_euclid(n as f64) * TAU / n as f64)
}

fn giro(o: V3, a: f64) -> Placement {
    Placement { origin: o, rot: [[a.cos(), a.sin(), 0.], [-a.sin(), a.cos(), 0.], [0., 0., 1.]] }
}

fn plano(r: &Receita) -> Result<Feito, String> {
    let (m, l) = (&r.medidas, &r.barras);
    let cinco = l.len() == 5;
    let d = l[l.len() - 1];
    // pontos das juntas na posição de montagem e em todas as conferidas, da base até a base
    let quatro = |q: &Quatro, a: f64| q.em(a, r.ramo).map(|p| vec![[0., 0.], [p.a[0], p.a[1]], [p.b[0], p.b[1]], [d, 0.]]);
    let (inicio, pts, todas) = if let (false, Some(q)) = (cinco, r.quatro()) {
        // no plano, os dois afastamentos são iguais e não mudam nada
        let q = Quatro::plano(q.comprimentos());
        let a = comeco(&q, r.ramo, r.inicio[0])?;
        let todas: Vec<_> = (0..POSICOES).filter_map(|i| quatro(&q, i as f64 * TAU / POSICOES as f64)).collect();
        ([a, 0.], quatro(&q, a).ok_or("as barras não se alcançam na posição de montagem")?, todas)
    } else {
        let c = r.cinco().ok_or("faltam medidas")?;
        let em = |a: f64, b: f64, ramo: bool| c.ponta(a, b, ramo).map(|p| vec![[0., 0.], [l[0] * a.cos(), l[0] * a.sin()], p, [d + l[3] * b.cos(), l[3] * b.sin()], [d, 0.]]);
        let livre = [(90., 90.), (120., 60.), (60., 120.), (150., 30.), (30., 150.), (180., 0.), (0., 180.)];
        let par = match r.inicio {
            [None, None] => livre.iter().map(|(a, b): &(f64, f64)| (a.to_radians(), b.to_radians())).find(|(a, b)| em(*a, *b, r.ramo).is_some()),
            [a, b] => Some((a.unwrap_or(PI / 2.), b.unwrap_or(PI / 2.))),
        };
        let (a, b) = par.ok_or("com essas medidas as barras não se alcançam: aumente as duas barras do meio")?;
        let n = 24;
        let g = |i: usize| i as f64 * TAU / n as f64;
        let todas: Vec<_> = (0..2 * n * n).filter_map(|k| em(g(k / 2 / n), g(k / 2 % n), k % 2 == 0)).collect();
        ([a, b], em(a, b, r.ramo).ok_or_else(|| format!("com as manivelas em {:.1}° e {:.1}° as barras não se alcançam", a.to_degrees(), b.to_degrees()))?, todas)
    };
    let nomes: &[(&'static str, &str, usize, usize)] = if cinco {
        &[("manivela_1", "Manivela 1", 0, 1), ("barra_1", "Barra 1", 1, 2), ("barra_2", "Barra 2", 3, 2), ("manivela_2", "Manivela 2", 4, 3)]
    } else {
        &[("manivela", "Manivela", 0, 1), ("acoplador", "Acoplador", 1, 2), ("balancim", "Balancim", 3, 2)]
    };
    let n = nomes.len();
    let passo = m.espessura + VAO;
    let altura = passo * (n + 1) as f64;
    let mut mo = Monte::novo(r);
    let coluna = coluna_livre(&todas, d, m.largura)?;
    let base = mo.peca(&r.prefixo, "base", base_em_c(d, coluna, altura, m)?);
    let mut membros = vec![mo.por("base", "Base", &base, Placement::default(), true)];
    for (i, (id, nome, de, ate)) in nomes.iter().enumerate() {
        let (p, q) = (pts[*de], pts[*ate]);
        let arq = mo.peca(&r.prefixo, id, barra(nome, l[i], m)?);
        membros.push(mo.por(*id, nome, &arq, giro([p[0], p[1], passo * (i + 1) as f64], (q[1] - p[1]).atan2(q[0] - p[0])), false));
    }
    membros.push(membros[0]);
    let arq = mo.peca(&r.prefixo, "pino", pino("Pino", 2. * m.espessura + VAO, m)?);
    const PINOS: [&str; 5] = ["pino_1", "pino_2", "pino_3", "pino_4", "pino_5"];
    let juntas: Vec<(&'static str, &str, JointKind)> = if cinco {
        vec![
            ("motor_1", "Motor 1", JointKind::Revolute),
            ("junta_a", "Manivela 1 e barra 1", JointKind::Cylindrical),
            ("ponta", "Ponta comum", JointKind::Spherical),
            ("junta_b", "Barra 2 e manivela 2", JointKind::Revolute),
            ("motor_2", "Motor 2", JointKind::Revolute),
        ]
    } else {
        vec![
            ("motor", "Motor", JointKind::Revolute),
            ("junta_a", "Manivela e acoplador", JointKind::Cylindrical),
            ("junta_b", "Acoplador e balancim", JointKind::Spherical),
            ("saida", "Saída", JointKind::Revolute),
        ]
    };
    let z = [0., 0., 1.];
    for i in 0..=n {
        let o = [pts[i][0], pts[i][1], passo * (i as f64 + 0.5)];
        let preso = i == 0 || i == n;
        let p = mo.por(PINOS[i], &format!("Pino {}", i + 1), &arq, Placement { origin: o, ..Default::default() }, preso);
        if !preso {
            // o pino vai com a barra que o carrega: a mais perto da base
            mo.asm.add_rigid(vec![membros[if 2 * i <= n { i } else { i + 1 }], p]);
        }
        // a última conta o giro da barra em relação à base, e não o contrário
        let (a, b) = if i == n { (membros[n + 1], membros[n]) } else { (membros[i], membros[i + 1]) };
        let (id, nome, kind) = &juntas[i];
        mo.juntar(*id, nome, kind.clone(), (a, z), (b, z), o);
    }
    Ok(mo.pronto(inicio, if cinco { 2 } else { 1 }))
}

fn a_reta(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (u, v) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let t = ((u[0] * v[0] + u[1] * v[1]) / (u[0] * u[0] + u[1] * u[1]).max(1e-12)).clamp(0., 1.);
    (v[0] - u[0] * t).hypot(v[1] - u[1] * t)
}

/// Lugar da coluna da base: o que menos estica as duas chapas sem ficar no caminho de barra nenhuma.
fn coluna_livre(todas: &[Vec<[f64; 2]>], d: f64, largura: f64) -> Result<[f64; 2], String> {
    let folga = largura + 2.;
    let alcance = todas.iter().flatten().fold(0f64, |m, p| m.max(p[0].abs()).max(p[1].abs())) + 2. * folga;
    let passo = (largura / 2.).round().max(1.);
    let n = (alcance / passo).ceil() as i64;
    let mut l: Vec<(f64, [f64; 2])> = (-n..=n)
        .flat_map(|i| (-n..=n).map(move |j| [i as f64 * passo, j as f64 * passo]))
        .map(|p| (p[0].hypot(p[1]) + (p[0] - d).hypot(p[1]), p))
        .collect();
    l.sort_by(|a, b| a.0.total_cmp(&b.0));
    l.into_iter().map(|x| x.1).find(|p| todas.iter().all(|t| t.windows(2).all(|s| a_reta(*p, s[0], s[1]) >= folga))).ok_or_else(|| "não achei lugar para a coluna da base".into())
}

// ------------------------------------------------------------------ eixos cruzados

/// Cápsula: segmento e raio.
type Capsula = (V3, V3, f64);

fn entre_segmentos(p1: V3, q1: V3, p2: V3, q2: V3) -> f64 {
    let (d1, d2, r) = (sub(q1, p1), sub(q2, p2), sub(p1, p2));
    let (a, e, f, c, b) = (dot(d1, d1), dot(d2, d2), dot(d2, r), dot(d1, r), dot(d1, d2));
    let (s, t);
    if a < 1e-12 && e < 1e-12 {
        return norm(r);
    } else if a < 1e-12 {
        (s, t) = (0., (f / e).clamp(0., 1.));
    } else if e < 1e-12 {
        (s, t) = ((-c / a).clamp(0., 1.), 0.);
    } else {
        let den = a * e - b * b;
        let s0 = if den > 1e-12 * a * e { ((b * f - c * e) / den).clamp(0., 1.) } else { 0. };
        let t0 = (b * s0 + f) / e;
        (s, t) = if t0 < 0. {
            ((-c / a).clamp(0., 1.), 0.)
        } else if t0 > 1. {
            (((b - c) / a).clamp(0., 1.), 1.)
        } else {
            (s0, t0)
        };
    }
    norm(sub(passo_em(p1, d1, s), passo_em(p2, d2, t)))
}

fn livres(a: &[Capsula], b: &[Capsula]) -> bool {
    a.iter().all(|x| b.iter().all(|y| entre_segmentos(x.0, x.1, y.0, y.1) - x.2 - y.2 >= MARGEM))
}

/// A barra plana como cápsulas lado a lado.
fn como_capsulas(pl: &Placement, l: f64, m: &Medidas) -> Vec<Capsula> {
    let meia = ((m.largura - m.espessura) / 2.).max(0.);
    // a menos de meia espessura uma da outra, o que sobra entre elas é menor que a margem
    let n = (4. * meia / m.espessura).ceil() as usize + 1;
    (0..n)
        .map(|i| {
            let y = if n == 1 { 0. } else { -meia + 2. * meia * i as f64 / (n - 1) as f64 };
            (pl.point([0., y, 0.]), pl.point([l, y, 0.]), m.espessura / 2.)
        })
        .collect()
}

/// Medidas da rótula e da biela, para a inclinação que o movimento pede.
struct Rotula {
    esfera: f64,
    olhal: f64,
    largura_olhal: f64,
    haste: f64,
    /// ângulo entre os dois olhais, em torno da biela
    fase: f64,
    /// inclinação que a abertura aceita
    limite: f64,
}

impl Rotula {
    /// Raio da esfera que contém o olhal em qualquer inclinação.
    fn envelope(&self) -> f64 {
        (self.olhal / 2.).hypot(self.largura_olhal / 2.)
    }
}

/// Diferença de giro entre o eixo da saída e o da entrada, vistos ao longo da biela, e quanto cada um é
/// perpendicular a ela.
fn fase(z: V3, u: V3, l: V3) -> (f64, f64, f64) {
    let (a, b) = (cross(l, z), cross(l, u));
    (dot(cross(a, b), l).atan2(dot(a, b)), norm(a), norm(b))
}

fn rotula(q: &Quatro, ramo: bool, m: &Medidas) -> Result<Rotula, String> {
    let (z, u) = (q.entrada.eixo, q.saida.eixo);
    let mut l: Vec<(f64, f64, f64)> = q.curva(ramo, POSICOES).iter().flatten().map(|p| fase(z, u, unit(sub(p.b, p.a)))).collect();
    for i in 1..l.len() {
        l[i].0 -= ((l[i].0 - l[i - 1].0) / TAU).round() * TAU;
    }
    let (lo, hi) = l.iter().fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x.0), b.max(x.0)));
    let fase = (lo + hi) / 2.;
    // cada olhal fica com metade da diferença de giro
    let pede = l.iter().map(|x| (x.1.min(x.2) * ((x.0 - fase) / 2.).cos()).clamp(-1., 1.).acos()).fold(0., f64::max);
    let limite = (pede + 8f64.to_radians()).max(25f64.to_radians());
    let esfera = 2.5 * m.pino;
    let furo = esfera / 2. + m.folga / 2.;
    // a borda do olhal encosta no pino quando ele se inclina mais que isto
    let largura_olhal = (2. * (furo - m.pino / 2. / limite.cos()) / limite.tan()).min(1.2 * m.pino);
    if limite > 60f64.to_radians() || largura_olhal < 0.45 * m.pino {
        return Err(format!(
            "a biela inclina {:.0}° sobre os pinos das rótulas, mais do que o olhal deixa: escolha barras com o acoplador mais longo, ou mude s2 e s4 para ele ficar mais perpendicular aos dois eixos",
            pede.to_degrees()
        ));
    }
    let r = Rotula { esfera, olhal: 2. * furo + (0.7 * m.pino).max(4.), largura_olhal, haste: (0.9 * largura_olhal).min(m.pino), fase, limite };
    if q.acoplador < 2.2 * r.envelope() {
        return Err(format!("o acoplador de {:.1} mm é curto para as duas rótulas de {:.1} mm: diminua `pino` ou aumente as barras", q.acoplador, r.olhal));
    }
    Ok(r)
}

fn biela(l: f64, x: &Rotula, m: &Medidas) -> Result<Document, String> {
    let mut p = Peca::nova("Acoplador", &m.material, &[("comprimento", l), ("esfera", x.esfera), ("folga", m.folga), ("olhal", x.olhal), ("espessura", x.largura_olhal), ("haste", x.haste)])?;
    // a haste começa no meio da parede do olhal, e os furos vêm depois
    let ini = p.plano("Comeco_da_haste", OriginPlane::YZ, "(olhal + esfera + folga)/4");
    p.prim("Haste", PrimKind::Cilindro, ini, "haste/2", "comprimento - (olhal + esfera + folga)/2", BoolOp::Add);
    let xy = PlaneRef::Origin(OriginPlane::XY);
    let b = p.plano_fixo("Olhal_da_saida", [0.; 3], [1., 0., 0.], [0., -x.fase.sin(), x.fase.cos()]);
    let furo = ((x.esfera + m.folga) / 2., "(esfera + folga)/2");
    p.discos("Olhal_A", xy, &[(0., "")], (x.olhal / 2., "olhal/2"), "espessura", BoolOp::Add);
    p.discos("Olhal_B", b, &[(l, "comprimento")], (x.olhal / 2., "olhal/2"), "espessura", BoolOp::Add);
    p.discos("Furo_A", xy, &[(0., "")], furo, "espessura + 1", BoolOp::Cut);
    p.discos("Furo_B", b, &[(l, "comprimento")], furo, "espessura + 1", BoolOp::Cut);
    Ok(p.0)
}

/// Apoio de um eixo: por onde sai do plano da rótula, distância até a barra e comprimento da bucha.
#[derive(Clone, Copy)]
struct Lado {
    centro: V3,
    /// do plano da rótula para a base
    fora: V3,
    ate_barra: f64,
    bucha: f64,
}

impl Lado {
    fn em(&self, k: f64) -> V3 {
        passo_em(self.centro, self.fora, k)
    }
    /// Começo da bucha, já do outro lado do vão.
    fn bucha(&self, m: &Medidas) -> f64 {
        self.ate_barra + m.espessura / 2. + VAO
    }
}

/// Base dos eixos cruzados: uma bucha em cada eixo e o tubo que as une.
fn base_tubular(lados: [Lado; 2], caminho: &[V3], m: &Medidas) -> Result<Document, String> {
    let tubo = 0.5 * m.largura;
    let mut p = Peca::nova("Base", &m.material, &[("largura", m.largura), ("bucha", lados[0].bucha), ("pino", m.pino), ("folga", m.folga), ("tubo", tubo)])?;
    let buchas: Vec<PlaneRef> = lados.iter().zip(["Apoio_da_entrada", "Apoio_da_saida"]).map(|(l, n)| p.plano_fixo(n, l.em(l.bucha(m)), de_lado(l.fora), l.fora)).collect();
    p.prim("Bucha_da_entrada", PrimKind::Cilindro, buchas[0], "largura/2", "bucha + largura/2", BoolOp::Add);
    for (i, s) in caminho.windows(2).enumerate() {
        let n = unit(sub(s[1], s[0]));
        let pl = p.plano_fixo(&format!("Trecho_{}", i + 1), s[0], de_lado(n), n);
        p.prim(&format!("Tubo_{}", i + 1), PrimKind::Cilindro, pl, "tubo/2", &format!("{:.6}", norm(sub(s[1], s[0]))), BoolOp::Add);
        if i + 2 < caminho.len() {
            let canto = p.plano_fixo(&format!("Canto_{}", i + 1), s[1], de_lado(n), n);
            // um pouco maior que o tubo: a emenda não fica com superfícies coincidentes
            p.prim(&format!("Cotovelo_{}", i + 1), PrimKind::Esfera, canto, "tubo*0.55", "0", BoolOp::Add);
        }
    }
    p.prim("Bucha_da_saida", PrimKind::Cilindro, buchas[1], "largura/2", "bucha + largura/2", BoolOp::Add);
    for (pl, n) in buchas.iter().zip(["Furo_da_entrada", "Furo_da_saida"]) {
        p.prim(n, PrimKind::Cilindro, *pl, "(pino + folga)/2", "bucha + 0.5", BoolOp::Cut);
    }
    Ok(p.0)
}

/// Lugar das duas barras planas com o mecanismo na posição `p`.
fn barras_em(q: &Quatro, p: &crate::barras4::Posicao, lados: &[Lado; 2]) -> [Placement; 2] {
    let u = q.saida.eixo;
    let x = rotvec([1., 0., 0.], vezes(u, p.saida));
    [giro(lados[0].em(lados[0].ate_barra), p.entrada), Placement { origin: lados[1].em(lados[1].ate_barra), rot: [x, cross(u, x), u] }]
}

/// O caminho mais curto de uma bucha à outra que não passa perto de nada que se move.
fn caminho(lados: &[Lado; 2], movel: &[Vec<Capsula>], m: &Medidas) -> Option<Vec<V3>> {
    let [a, b] = lados.map(|l| (l.em(l.bucha(m) + l.bucha + 0.3 * m.largura), l.fora));
    let tamanho = movel.iter().flatten().fold(0f64, |t, c| t.max(norm(sub(c.0, a.0))).max(norm(sub(c.1, a.0))));
    let meio = vezes(soma(a.0, b.0), 0.5);
    let mut desvios: Vec<Option<V3>> = vec![None];
    for i in 0..27 {
        let d = [i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1].map(f64::from);
        if d != [0.; 3] {
            desvios.extend([0.4, 0.7, 1., 1.4].map(|k| Some(passo_em(meio, unit(d), k * tamanho))));
        }
    }
    let mut l: Vec<(f64, Vec<V3>)> = vec![];
    for k in [0., 0.15, 0.3, 0.6, 1.] {
        for v in &desvios {
            let mut c = vec![a.0];
            if k > 0. {
                c.push(passo_em(a.0, a.1, k * tamanho));
            }
            c.extend(*v);
            if k > 0. {
                c.push(passo_em(b.0, b.1, k * tamanho));
            }
            c.push(b.0);
            if c.windows(2).all(|s| norm(sub(s[1], s[0])) > m.largura) {
                l.push((c.windows(2).map(|s| norm(sub(s[1], s[0]))).sum::<f64>() + 0.2 * tamanho * c.len() as f64, c));
            }
        }
    }
    l.sort_by(|x, y| x.0.total_cmp(&y.0));
    let raio = 0.275 * m.largura;
    l.into_iter().map(|x| x.1).find(|c| {
        let tubo: Vec<Capsula> = c.windows(2).map(|s| (s[0], s[1], raio)).collect();
        movel.iter().all(|x| livres(&tubo, x))
    })
}

fn cruzado(r: &Receita) -> Result<Feito, String> {
    let m = &r.medidas;
    let q = r.quatro().ok_or("faltam medidas")?;
    let inicio = comeco(&q, r.ramo, r.inicio[0])?;
    let rot = rotula(&q, r.ramo, m)?;
    let posicoes: Vec<_> = q.curva(r.ramo, POSICOES).into_iter().flatten().collect();
    let bucha = (0.8 * m.largura).max(m.espessura);
    let (z, u) = (q.entrada.eixo, q.saida.eixo);
    // a biela sai para o lado oposto ao da barra: começa pelo lado que ela menos visita
    let lado = |s: f64| if s > 0. { -1. } else { 1. };
    let (mut sa, mut sb) = (0., 0.);
    for p in &posicoes {
        let l = sub(p.b, p.a);
        sa += dot(l, z);
        sb -= dot(l, u);
    }
    let (sa, sb) = (lado(sa), lado(sb));
    let minimo = rot.envelope() + m.espessura / 2. + MARGEM + 0.5;
    let mut achado = None;
    'fora: for k in [1., 1.4, 2., 3.] {
        for (ka, kb) in [(1., 1.), (1., -1.), (-1., 1.), (-1., -1.)] {
            let lados = [(q.entrada.centro, z, sa * ka), (q.saida.centro, u, sb * kb)].map(|(c, e, s)| Lado { centro: c, fora: vezes(e, s), ate_barra: k * minimo, bucha });
            // buchas e pinos dos apoios não se movem
            let apoio = lados.map(|l| vec![(l.em(l.bucha(m)), l.em(l.bucha(m) + bucha + m.largura / 2.), m.largura / 2.), (l.em(l.ate_barra - m.espessura / 2.), l.em(l.bucha(m) + bucha), m.pino / 2.)]);
            if !livres(&apoio[0], &apoio[1]) {
                continue;
            }
            let mut movel = vec![];
            let livre = posicoes.iter().all(|p| {
                let pl = barras_em(&q, p, &lados);
                let placas = [como_capsulas(&pl[0], q.entrada.braco(), m), como_capsulas(&pl[1], q.saida.braco(), m)];
                let pinos = [(p.a, 0), (p.b, 1)].map(|(o, i)| vec![(o, passo_em(o, lados[i].fora, lados[i].ate_barra), m.pino / 2.), (o, o, rot.esfera / 2.)]);
                let haste = vec![(p.a, p.b, rot.haste / 2.), (p.a, p.a, rot.envelope()), (p.b, p.b, rot.envelope())];
                let ok = livres(&haste, &apoio[0])
                    && livres(&haste, &apoio[1])
                    && (0..2).all(|i| {
                        let o = 1 - i;
                        livres(&haste, &placas[i]) && livres(&placas[i], &apoio[o]) && livres(&pinos[i], &apoio[0]) && livres(&pinos[i], &apoio[1]) && livres(&pinos[i], &placas[o])
                    })
                    && livres(&placas[0], &placas[1])
                    && livres(&pinos[0], &pinos[1]);
                movel.push([placas.concat(), pinos.concat(), haste].concat());
                ok
            });
            if !livre {
                continue;
            }
            if let Some(c) = caminho(&lados, &movel, m) {
                achado = Some((lados, c));
                break 'fora;
            }
        }
    }
    let (lados, tubos) = achado.ok_or("não achei um jeito de montar sem as peças se atravessarem na volta: mude s2 e s4, afaste os eixos ou diminua `largura` e `pino`")?;
    let p = q.em(inicio, r.ramo).ok_or("as barras não se alcançam na posição de montagem")?;
    let pl = barras_em(&q, &p, &lados);

    let mut mo = Monte::novo(r);
    let arq = mo.peca(&r.prefixo, "base", base_tubular(lados, &tubos, m)?);
    let base = mo.por("base", "Base", &arq, Placement::default(), true);
    let arq = mo.peca(&r.prefixo, "manivela", barra("Manivela", q.entrada.braco(), m)?);
    let manivela = mo.por("manivela", "Manivela", &arq, pl[0], false);
    let arq = mo.peca(&r.prefixo, "acoplador", biela(q.acoplador, &rot, m)?);
    let l = unit(sub(p.b, p.a));
    let (f, _, _) = fase(z, u, l);
    // a fase da posição de montagem na mesma volta da fase média
    let f = f - ((f - rot.fase) / TAU).round() * TAU;
    let ez = rotvec(unit(sub(z, vezes(l, dot(z, l)))), vezes(l, (f - rot.fase) / 2.));
    let acoplador = mo.por("acoplador", "Acoplador", &arq, Placement { origin: p.a, rot: [l, cross(ez, l), ez] }, false);
    let arq = mo.peca(&r.prefixo, "balancim", barra("Balancim", q.saida.braco(), m)?);
    let balancim = mo.por("balancim", "Balancim", &arq, pl[1], false);

    let apoio = mo.peca(&r.prefixo, "pino", pino("Pino", m.espessura + VAO + bucha, m)?);
    let bola = mo.peca(&r.prefixo, "pino_esferico", pino_esferico("Pino esférico", lados[0].ate_barra + m.espessura / 2., rot.esfera, m)?);
    for (i, id) in ["pino_1", "pino_4"].into_iter().enumerate() {
        let la = &lados[i];
        let lugar = no_eixo(la.em(la.ate_barra + (VAO + bucha) / 2.), la.fora);
        mo.por(id, if i == 0 { "Pino 1" } else { "Pino 4" }, &apoio, lugar, true);
    }
    for (i, id, nome, o, dono) in [(0, "pino_2", "Pino 2", p.a, manivela), (1, "pino_3", "Pino 3", p.b, balancim)] {
        let c = mo.por(id, nome, &bola, no_eixo(o, lados[i].fora), false);
        mo.asm.add_rigid(vec![dono, c]);
    }
    let eb = rotvec(ez, vezes(l, rot.fase));
    mo.juntar("motor", "Motor", JointKind::Revolute, (base, z), (manivela, z), pl[0].origin);
    let ja = mo.juntar("junta_a", "Manivela e acoplador", JointKind::Spherical, (manivela, z), (acoplador, ez), p.a);
    let jb = mo.juntar("junta_b", "Acoplador e balancim", JointKind::Spherical, (acoplador, eb), (balancim, u), p.b);
    mo.juntar("saida", "Saída", JointKind::Revolute, (base, u), (balancim, u), pl[1].origin);
    for j in mo.asm.joints.iter_mut().filter(|j| j.id == ja || j.id == jb) {
        j.limites.inclinacao = Faixa::nova(0., rot.limite.to_degrees());
    }
    Ok(mo.pronto([inicio, 0.], 2))
}

/// Sistema com Z em `z` e X em qualquer perpendicular.
fn no_eixo(o: V3, z: V3) -> Placement {
    let x = de_lado(z);
    Placement { origin: o, rot: [x, cross(z, x), z] }
}

#[cfg(test)]
#[path = "barras4_pecas_tests.rs"]
mod tests;
