// SPDX-License-Identifier: LGPL-2.1-or-later
//! B613: padrão linear e circular dentro do sketch, com quantidade editável.
//!
//! As cópias são curvas comuns do sketch (entram no perfil, no desenho e na exportação sem caso
//! especial), mas não são livres: cada ponto de uma cópia é **função** de um ponto do original,
//! `q = T(p)`, com `T` a translação ou o giro da instância. O solver não ganha incógnita nem equação por
//! cópia: quando uma restrição lê o ponto `q`, ele calcula `T(p)` na hora. Daí vêm três efeitos:
//!
//! - os graus de liberdade não mudam com a quantidade (dezenas de cópias custam quase nada);
//! - cotar ou prender uma cópia move o original e todas as outras;
//! - trocar a quantidade é criar ou tirar curvas (`sincronizar_padroes`), sem mexer no que já existe: as
//!   cópias que ficam guardam os seus ids e, com eles, as cotas e os comandos que as usam.
//!
//! A correspondência entre os pontos não é gravada: sai da ordem dos pontos de cada curva e da sua cópia.
//! Assim, juntar ou trocar a ponta do original não deixa o padrão desencontrado.

use crate::expr;
use crate::sketch::{Curve, SkCurve, SketchData};
use crate::Id;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

type P2 = [f64; 2];
type Vars = HashMap<String, f64>;

/// Teto de instâncias: acima disso é quase sempre um valor digitado errado.
pub const PADRAO_MAX: usize = 500;

/// Padrão do sketch: as curvas de origem e as cópias que saem delas.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Padrao {
    pub id: Id,
    pub tipo: TipoPadrao,
    /// curvas de origem
    pub curvas: Vec<Id>,
    /// quantidade total, com o original (expressão)
    pub n: String,
    /// instâncias puladas, por posição (i, j); a original (0, 0) não se pula
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pular: Vec<(usize, usize)>,
    #[serde(default)]
    pub copias: Vec<Copia>,
}

/// Uma instância: `curvas` na mesma ordem das curvas de origem.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Copia {
    pub i: usize,
    pub j: usize,
    pub curvas: Vec<Id>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum TipoPadrao {
    Linear {
        /// linha que dá a direção (ou um eixo do sketch); sem ela, a horizontal
        #[serde(default)]
        direcao: Option<Id>,
        /// giro a partir da direção, em graus
        angulo: String,
        passo: String,
        /// `passo` é o comprimento do primeiro ao último, e não o espaço entre vizinhos
        #[serde(default)]
        total: bool,
        /// segunda direção, perpendicular à primeira: 1 = sem ela
        #[serde(default = "um")]
        n2: String,
        #[serde(default)]
        passo2: String,
    },
    Circular {
        centro: Id,
        /// ângulo total em graus; 360 distribui na volta inteira
        angulo: String,
    },
}

fn um() -> String {
    "1".into()
}

/// Como uma instância sai do original.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Transf {
    /// avanço `u` na direção (da linha ou da horizontal, girada de `ang`) e `v` na perpendicular
    Linear { linha: Option<(Id, Id)>, ang: f64, u: f64, v: f64 },
    Giro { centro: Id, ang: f64 },
}

fn gira(v: P2, a: f64) -> P2 {
    let (s, c) = a.sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c]
}

impl Transf {
    fn avanco(&self, pos: &dyn Fn(Id) -> P2) -> P2 {
        let Transf::Linear { linha, ang, u, v } = *self else { return [0., 0.] };
        let base = match linha {
            Some((a, b)) => {
                let (pa, pb) = (pos(a), pos(b));
                let d = [pb[0] - pa[0], pb[1] - pa[1]];
                let l = d[0].hypot(d[1]).max(1e-12);
                [d[0] / l, d[1] / l]
            }
            None => [1., 0.],
        };
        let d = gira(base, ang);
        [d[0] * u - d[1] * v, d[1] * u + d[0] * v]
    }
    pub(crate) fn aplica(&self, p: P2, pos: &dyn Fn(Id) -> P2) -> P2 {
        match *self {
            Transf::Linear { .. } => {
                let d = self.avanco(pos);
                [p[0] + d[0], p[1] + d[1]]
            }
            Transf::Giro { centro, ang } => {
                let c = pos(centro);
                let r = gira([p[0] - c[0], p[1] - c[1]], ang);
                [c[0] + r[0], c[1] + r[1]]
            }
        }
    }
    pub(crate) fn desfaz(&self, q: P2, pos: &dyn Fn(Id) -> P2) -> P2 {
        match *self {
            Transf::Linear { .. } => {
                let d = self.avanco(pos);
                [q[0] - d[0], q[1] - d[1]]
            }
            Transf::Giro { centro, ang } => Transf::Giro { centro, ang: -ang }.aplica(q, pos),
        }
    }
    /// A parte que age em direções (eixo da elipse, tangente da spline).
    pub(crate) fn vetor(&self, v: P2) -> P2 {
        match *self {
            Transf::Linear { .. } => v,
            Transf::Giro { ang, .. } => gira(v, ang),
        }
    }
    /// Pontos de que a transformação depende.
    fn apoios(&self) -> Vec<Id> {
        match *self {
            Transf::Linear { linha, .. } => linha.map(|(a, b)| vec![a, b]).unwrap_or_default(),
            Transf::Giro { centro, .. } => vec![centro],
        }
    }
}

/// Pontos e curvas das cópias, cada um com o seu original e a transformação.
#[derive(Clone, Default, Debug)]
pub(crate) struct Derivados {
    pub pontos: HashMap<Id, (Id, Transf)>,
    pub curvas: HashMap<Id, (Id, Transf)>,
}

impl Derivados {
    /// Posição de um ponto: a da cópia sai do original, em cadeia se o original também for cópia.
    pub fn pos(&self, id: Id, livre: &dyn Fn(Id) -> P2) -> P2 {
        match self.pontos.get(&id) {
            Some((s, t)) => t.aplica(self.pos(*s, livre), &|p| self.pos(p, livre)),
            None => livre(id),
        }
    }
    /// `de` depende (direta ou indiretamente) de `alvo`?
    fn depende(&self, de: Id, alvo: Id) -> bool {
        de == alvo || self.pontos.get(&de).is_some_and(|(s, t)| self.depende(*s, alvo) || t.apoios().into_iter().any(|a| self.depende(a, alvo)))
    }
    fn liga(&mut self, copia: Id, original: Id, t: Transf) {
        // ponto que dependeria dele mesmo (cópia juntada ao próprio original) fica livre
        if self.pontos.contains_key(&copia) || self.depende(original, copia) || t.apoios().into_iter().any(|a| self.depende(a, copia)) {
            return;
        }
        self.pontos.insert(copia, (original, t));
    }
    /// O ponto fica determinado quando o original e os apoios da transformação estão.
    pub fn determinado(&self, id: Id, livre: &dyn Fn(Id) -> bool) -> bool {
        match self.pontos.get(&id) {
            Some((s, t)) => self.determinado(*s, livre) && t.apoios().into_iter().all(|a| self.determinado(a, livre)),
            None => livre(id),
        }
    }
}

/// Quantidade escrita na expressão: inteira, de 1 ao teto.
pub fn quantidade(s: &str, vars: &Vars) -> Result<usize, String> {
    let v = expr::eval_str(s, vars).map_err(|e| format!("quantidade do padrão = '{s}': {e}"))?;
    let n = v.round();
    if (v - n).abs() > 1e-6 || n < 1. {
        return Err(format!("a quantidade do padrão precisa ser um número inteiro a partir de 1 (veio {v})"));
    }
    if n > PADRAO_MAX as f64 {
        return Err(format!("o padrão aceita até {PADRAO_MAX} instâncias (veio {n})"));
    }
    Ok(n as usize)
}

impl Padrao {
    /// Quantidades nas duas direções.
    pub fn quantidades(&self, vars: &Vars) -> Result<(usize, usize), String> {
        let n = quantidade(&self.n, vars)?;
        let n2 = match &self.tipo {
            TipoPadrao::Linear { n2, .. } => quantidade(n2, vars)?,
            TipoPadrao::Circular { .. } => 1,
        };
        if n * n2 > PADRAO_MAX {
            return Err(format!("o padrão aceita até {PADRAO_MAX} instâncias (veio {})", n * n2));
        }
        Ok((n, n2))
    }
    /// Expressões do padrão, para os parâmetros renomeados e as unidades.
    pub fn exprs_mut(&mut self) -> Vec<&mut String> {
        let mut v = vec![&mut self.n];
        match &mut self.tipo {
            TipoPadrao::Linear { angulo, passo, n2, passo2, .. } => v.extend([angulo, passo, n2, passo2]),
            TipoPadrao::Circular { angulo, .. } => v.push(angulo),
        }
        v
    }
    fn transf(&self, sk: &SketchData, vars: &Vars) -> Result<impl Fn(usize, usize) -> Transf, String> {
        let val = |s: &str, nome: &str| expr::eval_str(s, vars).map_err(|e| format!("{nome} do padrão = '{s}': {e}"));
        let (n, _) = self.quantidades(vars)?;
        let vaos = n.saturating_sub(1).max(1) as f64;
        let (base, u, v) = match &self.tipo {
            TipoPadrao::Linear { direcao, angulo, passo, total, n2, passo2 } => {
                let linha = direcao.and_then(|l| match sk.curve(l).map(|c| &c.geom) {
                    Some(Curve::Line { a, b }) => Some((*a, *b)),
                    _ => None,
                });
                let p = val(passo, "passo")?;
                let p2 = if quantidade(n2, vars)? > 1 { val(passo2, "2º passo")? } else { 0. };
                (Transf::Linear { linha, ang: val(angulo, "ângulo")?.to_radians(), u: 0., v: 0. }, if *total { p / vaos } else { p }, p2)
            }
            TipoPadrao::Circular { centro, angulo } => {
                let a = val(angulo, "ângulo")?;
                // volta inteira: o último não cai sobre o primeiro
                let volta = (a.abs() - 360.).abs() < 1e-9;
                (Transf::Giro { centro: *centro, ang: 0. }, (a / if volta { n as f64 } else { vaos }).to_radians(), 0.)
            }
        };
        Ok(move |i: usize, j: usize| match base {
            Transf::Linear { linha, ang, .. } => Transf::Linear { linha, ang, u: u * i as f64, v: v * j as f64 },
            Transf::Giro { centro, .. } => Transf::Giro { centro, ang: u * i as f64 },
        })
    }
}

impl SketchData {
    /// Padrão a que a curva pertence, como original ou como cópia.
    pub fn padrao_da_curva(&self, c: Id) -> Option<&Padrao> {
        self.padroes.iter().find(|p| p.copias.iter().any(|k| k.curvas.contains(&c))).or_else(|| self.padroes.iter().find(|p| p.curvas.contains(&c)))
    }
    pub fn padrao(&self, id: Id) -> Option<&Padrao> {
        self.padroes.iter().find(|p| p.id == id)
    }
    pub fn padrao_mut(&mut self, id: Id) -> Option<&mut Padrao> {
        self.padroes.iter_mut().find(|p| p.id == id)
    }
    /// A curva é cópia de um padrão (e não o original).
    pub fn e_copia(&self, c: Id) -> bool {
        self.padroes.iter().any(|p| p.copias.iter().any(|k| k.curvas.contains(&c)))
    }
    /// Original de que a curva saiu; a própria curva se ela não é cópia.
    pub fn original_de(&self, c: Id) -> Id {
        let mut c = c;
        for _ in 0..=self.padroes.len() {
            let acima = self.padroes.iter().find_map(|p| p.copias.iter().find_map(|k| k.curvas.iter().position(|x| *x == c)).and_then(|i| p.curvas.get(i).copied()));
            match acima {
                Some(o) if o != c => c = o,
                _ => break,
            }
        }
        c
    }
    /// O ponto é de uma cópia: a posição dele vem do original, então ele não se junta a outro.
    pub fn e_ponto_de_copia(&self, p: Id) -> bool {
        !self.padroes.is_empty() && self.padroes.iter().any(|d| d.copias.iter().any(|k| k.curvas.iter().zip(&d.curvas).any(|(c, s)| self.pares(*s, *c).into_iter().any(|(a, b)| b == p && a != p))))
    }

    /// Junta o ponto `de` ao ponto `em`. Ponto de cópia não se funde em outro: a posição dele é calculada,
    /// e a fusão tiraria a cópia do lugar. Então a outra ponta vai até ele ou, se também não pode mudar de
    /// dono (fixa, de outra cópia ou do próprio original), os dois ficam coincidentes.
    pub fn juntar(&mut self, al: &mut impl FnMut() -> Id, de: Id, em: Id) {
        if !self.e_ponto_de_copia(de) {
            return self.merge_points(de, em);
        }
        let preso = self.point(em).is_some_and(|p| p.fixed) || self.e_ponto_de_copia(em);
        let de_original = self.padroes.iter().flat_map(|p| &p.curvas).filter_map(|c| self.curve(*c)).any(|c| Self::curve_points(&c.geom).contains(&em));
        if preso || de_original {
            self.add_constraint(al, crate::sketch::Kind::Coincident(de, em));
        } else {
            self.merge_points(em, de);
        }
    }

    /// Pares (ponto do original, ponto da cópia); vazio se as curvas não têm a mesma forma.
    fn pares(&self, original: Id, copia: Id) -> Vec<(Id, Id)> {
        let (Some(a), Some(b)) = (self.curve(original), self.curve(copia)) else { return vec![] };
        let (pa, pb) = (Self::curve_points(&a.geom), Self::curve_points(&b.geom));
        if std::mem::discriminant(&a.geom) != std::mem::discriminant(&b.geom) || pa.len() != pb.len() {
            return vec![];
        }
        pa.into_iter().zip(pb).collect()
    }

    /// Cópias como função dos originais, com os valores de agora. Expressão inválida vira erro e o
    /// padrão dela fica parado onde está.
    pub(crate) fn derivados(&self, vars: &Vars, erros: &mut Vec<String>) -> Derivados {
        let mut d = Derivados::default();
        for p in &self.padroes {
            let t = match p.transf(self, vars) {
                Ok(t) => t,
                Err(e) => {
                    erros.push(e);
                    continue;
                }
            };
            for k in &p.copias {
                let t = t(k.i, k.j);
                for (o, c) in p.curvas.iter().zip(&k.curvas) {
                    let pares = self.pares(*o, *c);
                    if pares.is_empty() {
                        continue;
                    }
                    d.curvas.insert(*c, (*o, t));
                    for (a, b) in pares.into_iter().filter(|(a, b)| a != b) {
                        d.liga(b, a, t);
                    }
                }
            }
        }
        d
    }

    /// Escreve nas cópias a posição, o raio, o eixo da elipse e as tangentes que vêm do original.
    pub(crate) fn escreve_copias(&mut self, d: &Derivados) {
        if d.curvas.is_empty() {
            return;
        }
        let pts: Vec<(Id, P2)> = d.pontos.keys().map(|q| (*q, d.pos(*q, &|p| self.pos(p)))).collect();
        for (id, q) in pts {
            if let Some(p) = self.point_mut(id) {
                (p.x, p.y) = (q[0], q[1]);
            }
        }
        // na ordem dos padrões: cópia de cópia lê a anterior já escrita
        let ordem: Vec<Id> = self.padroes.iter().flat_map(|p| p.copias.iter().flat_map(|k| k.curvas.clone())).filter(|c| d.curvas.contains_key(c)).collect();
        for c in ordem {
            let (o, t) = d.curvas[&c];
            match self.curve(o).map(|x| x.geom.clone()) {
                Some(Curve::Circle { r, .. }) => {
                    if let Some(Curve::Circle { r: rc, .. }) = self.curves.iter_mut().find(|x| x.id == c).map(|x| &mut x.geom) {
                        *rc = r;
                    }
                }
                Some(Curve::Ellipse { major, minor, t0, t1, .. }) => {
                    if let Some(Curve::Ellipse { major: mc, minor: nc, t0: a, t1: b, .. }) = self.curves.iter_mut().find(|x| x.id == c).map(|x| &mut x.geom) {
                        (*mc, *nc, *a, *b) = (t.vetor(major), minor, t0, t1);
                    }
                }
                Some(Curve::Spline { .. }) => {
                    let pares = self.pares(o, c);
                    let novas: Vec<(Id, P2)> = pares.iter().filter_map(|(a, b)| Some((*b, t.vetor(self.spline_tan.iter().find(|x| x.curve == o && x.point == *a)?.dir)))).collect();
                    self.spline_tan.retain(|x| x.curve != c);
                    for (p, dir) in novas {
                        self.set_spline_tangent(c, p, Some(dir));
                    }
                }
                _ => {}
            }
        }
    }

    /// Cria o padrão e as suas cópias. `None` sem curva que sirva ou com valor que não se calcula.
    pub fn add_padrao(&mut self, al: &mut impl FnMut() -> Id, tipo: TipoPadrao, curvas: &[Id], n: &str, vars: &Vars) -> Result<Id, String> {
        // da elipse só a curva se repete: os eixos servem para cotar o original
        let eixo_de_elipse = |c: Id| self.elipse_de(c).is_some_and(|e| e.curva != c && curvas.contains(&e.curva));
        let curvas: Vec<Id> = curvas.iter().copied().filter(|c| self.curve(*c).is_some() && !self.e_eixo(*c) && !eixo_de_elipse(*c)).collect();
        if curvas.is_empty() {
            return Err("selecione as curvas a repetir".into());
        }
        let id = al();
        let p = Padrao { id, tipo, curvas, n: n.to_string(), pular: vec![], copias: vec![] };
        drop(p.transf(self, vars)?);
        self.padroes.push(p);
        self.sincronizar_padroes(al, vars)?;
        Ok(id)
    }

    /// Deixa as cópias de acordo com a quantidade e com a forma atual dos originais: cria as que
    /// faltam, tira as que sobram e refaz a que mudou de estrutura. As que continuam guardam os ids.
    /// Devolve se algo mudou.
    pub fn sincronizar_padroes(&mut self, al: &mut impl FnMut() -> Id, vars: &Vars) -> Result<bool, String> {
        if self.padroes.is_empty() {
            return Ok(false);
        }
        let mut mudou = false;
        let mut erro = None;
        for k in 0..self.padroes.len() {
            let p = self.padroes[k].clone();
            let (n, n2) = match p.quantidades(vars) {
                Ok(q) => q,
                Err(e) => {
                    erro.get_or_insert(e);
                    continue;
                }
            };
            let alvo: Vec<(usize, usize)> = (0..n2).flat_map(|j| (0..n).map(move |i| (i, j))).filter(|x| *x != (0, 0) && !p.pular.contains(x)).collect();
            let (ficam, saem): (Vec<Copia>, Vec<Copia>) = p.copias.iter().cloned().partition(|c| alvo.contains(&(c.i, c.j)));
            let centro = if let TipoPadrao::Circular { centro, .. } = p.tipo { Some(centro) } else { None };
            // domínio que já levava o padrão inteiro recebe também as cópias novas
            let cheios: Vec<Id> = self.dominios.iter().filter(|d| !p.copias.is_empty() && p.curvas.iter().chain(p.copias.iter().flat_map(|c| &c.curvas)).all(|c| d.curvas.contains(c))).map(|d| d.id).collect();
            if !saem.is_empty() {
                mudou = true;
                self.padroes[k].copias = ficam.clone();
                self.tira_curvas(&saem.iter().flat_map(|c| c.curvas.clone()).collect::<Vec<_>>());
            }
            let mut novas = vec![];
            for (i, j) in alvo {
                let velha = ficam.iter().find(|c| (c.i, c.j) == (i, j));
                let inteira = |c: &Copia| c.curvas.len() == p.curvas.len() && p.curvas.iter().zip(&c.curvas).all(|(o, q)| !self.pares(*o, *q).is_empty());
                if let Some(c) = velha.filter(|c| inteira(c)) {
                    for (o, q) in p.curvas.iter().zip(&c.curvas) {
                        let cons = self.curve(*o).is_some_and(|x| x.construction);
                        if let Some(x) = self.curves.iter_mut().find(|x| x.id == *q && x.construction != cons) {
                            x.construction = cons;
                            mudou = true;
                        }
                    }
                    novas.push(c.clone());
                    continue;
                }
                mudou = true;
                // o centro do giro não anda: a cópia usa o próprio ponto
                let mut mapa: HashMap<Id, Id> = centro.map(|c| (c, c)).into_iter().collect();
                let mut curvas = vec![];
                let antigos: Vec<Id> = velha.map(|c| c.curvas.iter().filter_map(|q| self.curve(*q)).flat_map(|q| Self::curve_points(&q.geom)).collect()).unwrap_or_default();
                for (pos, o) in p.curvas.iter().enumerate() {
                    let Some(orig) = self.curve(*o).cloned() else { continue };
                    for q in Self::curve_points(&orig.geom) {
                        if let std::collections::hash_map::Entry::Vacant(v) = mapa.entry(q) {
                            let a = self.pos(q);
                            v.insert(self.add_point(al, a[0], a[1]));
                        }
                    }
                    let geom = remapeia(&orig.geom, &mapa);
                    // a curva refeita guarda o id: quem a usa por nome continua achando
                    match velha.and_then(|c| c.curvas.get(pos)).and_then(|q| self.curves.iter_mut().find(|x| x.id == *q)) {
                        Some(x) => {
                            x.geom = geom;
                            curvas.push(x.id);
                        }
                        None => {
                            let id = al();
                            self.curves.push(SkCurve { id, construction: orig.construction, geom });
                            curvas.push(id);
                        }
                    }
                }
                self.tira_pontos_soltos(&antigos);
                novas.push(Copia { i, j, curvas });
            }
            self.padroes[k].copias = novas.clone();
            for d in self.dominios.iter_mut().filter(|d| cheios.contains(&d.id)) {
                for c in novas.iter().flat_map(|c| &c.curvas) {
                    if !d.curvas.contains(c) {
                        d.curvas.push(*c);
                    }
                }
            }
        }
        if mudou {
            self.prune_constraints();
        }
        let d = self.derivados(vars, &mut vec![]);
        self.escreve_copias(&d);
        match erro {
            Some(e) => Err(e),
            None => Ok(mudou),
        }
    }

    /// Tira só as curvas dadas e os pontos que ficaram sem uso.
    pub(crate) fn tira_curvas(&mut self, ids: &[Id]) {
        let pts: Vec<Id> = ids.iter().filter_map(|c| self.curve(*c)).flat_map(|c| Self::curve_points(&c.geom)).collect();
        self.curves.retain(|c| !ids.contains(&c.id));
        self.tira_pontos_soltos(&pts);
    }
    fn tira_pontos_soltos(&mut self, candidatos: &[Id]) {
        let usados: HashSet<Id> = self
            .curves
            .iter()
            .flat_map(|c| Self::curve_points(&c.geom))
            .chain(self.padroes.iter().filter_map(|p| if let TipoPadrao::Circular { centro, .. } = p.tipo { Some(centro) } else { None }))
            .collect();
        self.points.retain(|p| usados.contains(&p.id) || !candidatos.contains(&p.id));
    }

    /// O que sai junto quando a pessoa apaga `id`: a instância inteira de uma cópia (que fica pulada), as
    /// cópias de um original e as peças de uma elipse. Devolve todas as curvas a tirar.
    pub(crate) fn sai_junto(&mut self, id: Id) -> Vec<Id> {
        let mut fora = vec![id];
        let mut k = 0;
        while k < fora.len() {
            let c = fora[k];
            k += 1;
            // um pedaço de elipse aparada sai sozinho enquanto outro usar os mesmos eixos
            let outro = |e: &crate::sketch_elipse::EixosElipse| e.curva == c && self.pedacos_da_elipse(e).iter().any(|p| !fora.contains(p));
            let mut mais: Vec<Id> = self.elipses.iter().filter(|e| [e.curva, e.maior, e.menor].contains(&c) && !outro(e)).flat_map(|e| [e.curva, e.maior, e.menor]).collect();
            for p in &mut self.padroes {
                if let Some(i) = p.copias.iter().position(|x| x.curvas.contains(&c)) {
                    let x = p.copias.remove(i);
                    p.pular.push((x.i, x.j));
                    mais.extend(x.curvas);
                }
                if let Some(i) = p.curvas.iter().position(|x| *x == c) {
                    p.curvas.remove(i);
                    for x in &mut p.copias {
                        if i < x.curvas.len() {
                            mais.push(x.curvas.remove(i));
                        }
                    }
                }
            }
            for m in mais {
                if !fora.contains(&m) {
                    fora.push(m);
                }
            }
        }
        fora
    }

    /// Padrão sem original ou sem centro deixa de existir; as cópias que sobraram viram curvas livres.
    pub(crate) fn arruma_padroes(&mut self) {
        if self.padroes.is_empty() {
            return;
        }
        let curvas: HashSet<Id> = self.curves.iter().map(|c| c.id).collect();
        let pontos: HashSet<Id> = self.points.iter().map(|p| p.id).collect();
        self.padroes.retain_mut(|p| {
            // original trocado por outra ferramenta (aparar em dois, por exemplo): as cópias dele ficam livres
            for i in (0..p.curvas.len()).rev() {
                if !curvas.contains(&p.curvas[i]) {
                    p.curvas.remove(i);
                    for x in p.copias.iter_mut().filter(|x| i < x.curvas.len()) {
                        x.curvas.remove(i);
                    }
                }
            }
            if let TipoPadrao::Linear { direcao, .. } = &mut p.tipo {
                *direcao = direcao.filter(|d| curvas.contains(d));
            }
            !p.curvas.is_empty() && !matches!(p.tipo, TipoPadrao::Circular { centro, .. } if !pontos.contains(&centro))
        });
    }

    /// Apaga o padrão com as cópias; `soltar` guarda as cópias como curvas comuns.
    pub fn remover_padrao(&mut self, id: Id, soltar: bool) {
        let Some(k) = self.padroes.iter().position(|p| p.id == id) else { return };
        let p = self.padroes.remove(k);
        if !soltar {
            self.tira_curvas(&p.copias.iter().flat_map(|c| c.curvas.clone()).collect::<Vec<_>>());
        }
        self.prune_constraints();
    }
}

/// A mesma forma com os pontos trocados pelo mapa.
pub(crate) fn remapeia(g: &Curve, m: &HashMap<Id, Id>) -> Curve {
    let f = |x: &Id| m.get(x).copied().unwrap_or(*x);
    match g {
        Curve::Line { a, b } => Curve::Line { a: f(a), b: f(b) },
        Curve::Circle { c, r } => Curve::Circle { c: f(c), r: *r },
        Curve::Arc { c, s, e } => Curve::Arc { c: f(c), s: f(s), e: f(e) },
        Curve::Point { p } => Curve::Point { p: f(p) },
        Curve::Spline { pts } => Curve::Spline { pts: pts.iter().map(f).collect() },
        Curve::Ellipse { c, s, e, major, minor, t0, t1 } => Curve::Ellipse { c: f(c), s: f(s), e: f(e), major: *major, minor: *minor, t0: *t0, t1: *t1 },
    }
}

#[cfg(test)]
#[path = "sketch_padrao_testes.rs"]
mod testes;
