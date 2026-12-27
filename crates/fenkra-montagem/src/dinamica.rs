// SPDX-License-Identifier: LGPL-2.1-or-later
//! Dinâmica do mecanismo: peso, forças, torques, atrito, batentes e contato entre peças.
//!
//! As juntas e restrições são as mesmas do solucionador de posição. A cada passo a velocidade nova
//! sai das forças aplicadas e dos impulsos que mantêm as juntas fechadas; os batentes, os contatos e o
//! atrito entram como desigualdades (só empurram, e o atrito vai até o limite dele). As reações das
//! juntas são esses impulsos divididos pelo passo.
//!
//! Unidades de dentro: mm, kg e s, com força em kg·mm/s² (mN) e torque em kg·mm²/s² (µN·m). O que entra
//! e sai é N e N·m. As peças são rígidas: não há deformação nem folga de fabricação.

use std::collections::{HashMap, HashSet};

use fenkra_core::expr;

use crate::kin::{medir_grau, Grau, Joint, JointKind};
use crate::solve::{all_residuals, bodies, guardar_giros_mates, place, Bodies, Escopo};
use crate::*;

/// Aceleração da gravidade padrão, mm/s².
pub const G: f64 = 9806.65;

/// Massa de uma peça no sistema dela: kg, centro em mm e [xx, yy, zz, xy, xz, yz] em kg·mm² no centro.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Massa {
    pub kg: f64,
    pub centro: V3,
    pub inercia: [f64; 6],
}

/// Triângulos de uma peça no sistema dela, para o contato.
#[derive(Clone, Debug, Default)]
pub struct MalhaContato {
    pub v: Vec<V3>,
    pub t: Vec<[u32; 3]>,
}

/// Par de peças que pode se tocar.
#[derive(Clone, Debug)]
pub struct Contato {
    pub a: Id,
    pub b: Id,
    pub atrito: f64,
    /// 0 não quica, 1 devolve toda a velocidade
    pub restituicao: f64,
}

/// Esforço num grau da junta, em N·m (giro) ou N (curso). A fórmula pode usar `t` (s), `q` (posição, graus
/// ou mm) e `v` (velocidade, graus/s ou mm/s): `-2*q` é uma mola e `-0,1*v` um amortecedor.
#[derive(Clone, Debug)]
pub struct EsforcoJunta {
    pub junta: Id,
    pub grau: Grau,
    pub formula: String,
}

/// Força em N num ponto da peça (sistema dela), com direção fixa no mundo. Fórmulas em `t`.
#[derive(Clone, Debug)]
pub struct ForcaPonto {
    pub comp: Id,
    pub ponto: V3,
    pub forca: [String; 3],
}

/// Atrito de uma junta: coeficiente e raio (mm) em que a superfície escorrega.
#[derive(Clone, Copy, Debug)]
pub struct AtritoJunta {
    pub junta: Id,
    pub mi: f64,
    pub raio: f64,
}

#[derive(Clone, Debug)]
pub struct Cenario {
    pub massas: HashMap<Id, Massa>,
    /// mm/s², no mundo
    pub gravidade: V3,
    pub esforcos: Vec<EsforcoJunta>,
    pub forcas: Vec<ForcaPonto>,
    pub atritos: Vec<AtritoJunta>,
    pub contatos: Vec<Contato>,
    pub malhas: HashMap<Id, MalhaContato>,
    /// velocidade inicial de juntas: graus/s ou mm/s
    pub inicio: Vec<(Id, Grau, f64)>,
    /// passo da conta, s
    pub passo: f64,
}

impl Default for Cenario {
    fn default() -> Self {
        Cenario {
            massas: HashMap::new(),
            gravidade: [0., 0., -G],
            esforcos: vec![],
            forcas: vec![],
            atritos: vec![],
            contatos: vec![],
            malhas: HashMap::new(),
            inicio: vec![],
            passo: 5e-4,
        }
    }
}

/// O que uma junta sente num instante.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EstadoJunta {
    /// graus e mm desde a criação
    pub giro: f64,
    pub curso: f64,
    /// graus/s e mm/s
    pub vel_giro: f64,
    pub vel_curso: f64,
    /// força (N) e momento no centro da junta (N·m) que a peça A faz na B, no mundo
    pub forca: V3,
    pub momento: V3,
    /// torque (N·m) ou força (N) do comando da junta: o que o motor precisa fazer
    pub comando: f64,
    /// torque (N·m) ou força (N) do batente; positivo empurra no sentido do grau
    pub batente: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EstadoContato {
    pub a: Id,
    pub b: Id,
    /// ponto médio no mundo
    pub ponto: V3,
    /// força em N que A faz em B
    pub forca: V3,
}

#[derive(Clone, Debug)]
pub struct Instante {
    pub t: f64,
    pub lugares: HashMap<Id, Placement>,
    pub juntas: HashMap<Id, EstadoJunta>,
    pub contatos: Vec<EstadoContato>,
    /// energia de movimento e de altura, em J
    pub cinetica: f64,
    pub potencial: f64,
    /// maior erro das juntas depois do passo (mm)
    pub erro: f64,
    /// uma peça bateu neste passo: as forças dele são o impulso dividido pelo passo, e só servem com a
    /// energia da batida (`Resultado::batidas` e `fins`)
    pub choque: bool,
    /// o que age em cada peça, para levar à análise de tensão
    pub pecas: HashMap<Id, NaPeca>,
}

/// Movimento de uma peça e tudo o que as outras fazem nela, no mundo.
#[derive(Clone, Debug, Default)]
pub struct NaPeca {
    /// centro de massa (mm), giro (rad/s) e as acelerações do centro (mm/s²) e do giro (rad/s²)
    pub centro: V3,
    pub giro: V3,
    pub aceleracao: V3,
    pub acel_giro: V3,
    pub puxoes: Vec<Puxao>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Origem {
    Junta(Id),
    /// índice em `Cenario::contatos`
    Contato(usize),
    /// índice em `Cenario::forcas`
    Forca(usize),
}

/// Força (N) e momento em torno do ponto (N·m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Puxao {
    pub origem: Origem,
    pub ponto: V3,
    pub forca: V3,
    pub momento: V3,
}

#[derive(Clone, Debug, Default)]
pub struct Resultado {
    pub instantes: Vec<Instante>,
    /// há apoios sobrando: o movimento está certo, mas a divisão das reações entre eles não é única
    pub hiperestatico: bool,
    /// por junta: força, momento, comando e batente, olhando todos os passos e não só os quadros
    pub picos: HashMap<Id, [Pico; 4]>,
    /// um por contato pedido, na mesma ordem; `None` se as peças não se tocaram
    pub toques: Vec<Option<Toque>>,
    /// o passo de maior força de cada contato, na mesma ordem
    pub batidas: Vec<Option<Batida>>,
    /// pancada mais forte de cada junta no fim de curso dela
    pub fins: HashMap<Id, Batida>,
}

/// O instante mais forte de um contato: o que age em cada peça nele e a energia que o choque tirou.
#[derive(Clone, Debug, Default)]
pub struct Batida {
    pub t: f64,
    /// força do passo (N): num choque é o impulso dividido pelo passo, e só serve de proporção
    pub forca: f64,
    /// energia que as peças perderam no passo, em J: a que deforma o material na batida
    pub energia: f64,
    pub lugares: HashMap<Id, Placement>,
    pub pecas: HashMap<Id, NaPeca>,
}

/// Maior valor de uma reação, na média de `JANELA`. Numa batida a força de um passo só é o impulso
/// dividido pelo passo: mudaria com o passo escolhido, e não diz nada da peça.
#[derive(Clone, Debug, Default)]
pub struct Pico {
    pub t: f64,
    pub valor: f64,
    ultimos: std::collections::VecDeque<f64>,
}

/// Tempo da média dos picos, em s.
pub const JANELA: f64 = 0.01;

impl Pico {
    fn ver(&mut self, t: f64, h: f64, x: f64) {
        self.ultimos.push_back(x);
        if self.ultimos.len() > (JANELA / h).round().max(1.) as usize {
            self.ultimos.pop_front();
        }
        let m = self.ultimos.iter().sum::<f64>() / self.ultimos.len() as f64;
        if m.abs() > self.valor.abs() {
            (self.t, self.valor) = (t, m);
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Toque {
    pub tocou: f64,
    pub largou: f64,
    pub forca: Pico,
    /// soma da força no tempo, em N·s
    pub impulso: f64,
}

impl Resultado {
    fn anotar(&mut self, ce: &Cenario, i: &Instante, h: f64) {
        for (id, e) in &i.juntas {
            let x = [norm(e.forca), norm(e.momento), e.comando, e.batente];
            self.picos.entry(*id).or_default().iter_mut().zip(x).for_each(|(p, x)| p.ver(i.t, h, x));
        }
        self.toques.resize(ce.contatos.len(), None);
        for (c, o) in ce.contatos.iter().zip(&mut self.toques) {
            match (i.contatos.iter().find(|x| x.a == c.a && x.b == c.b), o) {
                (Some(x), o) => {
                    let f = norm(x.forca);
                    let o = o.get_or_insert_with(|| Toque { tocou: i.t, ..Default::default() });
                    o.largou = i.t;
                    o.impulso += f * h;
                    o.forca.ver(i.t, h, f);
                }
                (None, Some(o)) => o.forca.ver(i.t, h, 0.),
                _ => {}
            }
        }
    }
}

/// Massa e, se pedida, a malha de contato de uma peça, da forma já calculada. Corpos de materiais
/// diferentes são medidos um a um, o que recalcula a peça.
pub fn dados_da_peca(doc: &fenkra_core::Document, forma: &fenkra_kernel::Shape, com_malha: bool) -> Result<(Massa, MalhaContato), String> {
    use fenkra_core::materiais;
    use fenkra_solidos::massa;
    let mut dens: Vec<f64> = doc.collectors.iter().filter(|c| c.visible).map(|c| materiais::densidade(&materiais::material_do_corpo(doc, c.id))).collect();
    dens.dedup();
    let c = match dens[..] {
        [d] => massa::massa_do_shape(forma, d),
        _ => massa::relatorio_massa(doc).total,
    }
    .ok_or("a peça não tem sólido para pesar")?;
    let mut m = MalhaContato::default();
    if com_malha {
        let q = fenkra_solidos::tesselar(forma, &Default::default()).map_err(|e| e.to_string())?;
        m.v = q.positions.chunks_exact(3).map(|p| [p[0] as f64, p[1] as f64, p[2] as f64]).collect();
        m.t = q.indices.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect();
    }
    Ok((Massa { kg: c.massa_kg, centro: c.centro, inercia: c.inercia }, m))
}

/// Põe no cenário as massas das peças móveis e as malhas das que estão em contato.
pub fn carregar(a: &Assembly, dir: Option<&std::path::Path>, cache: &mut crate::load::PartCache, ce: &mut Cenario) -> Result<(), String> {
    let toca: HashSet<Id> = ce.contatos.iter().flat_map(|c| [c.a, c.b]).collect();
    for n in a.nodes.iter().filter(|n| !n.fixed || toca.contains(&n.id)) {
        let NodeKind::Part { path } = &n.kind else {
            if matches!(n.kind, NodeKind::SubAssembly { .. }) {
                return Err(format!("{}: a simulação com forças ainda não abre subconjunto móvel; fixe-o ou insira as peças dele", n.name));
            }
            continue;
        };
        let p = cache.get_config(&crate::load::full_path(dir, path), true, a.config_de(n.id))?;
        let f = p.shape.as_ref().ok_or_else(|| format!("{}: sem sólido", n.name))?;
        let (m, v) = dados_da_peca(&p.doc, f, toca.contains(&n.id)).map_err(|e| format!("{}: {e}", n.name))?;
        ce.massas.insert(n.id, m);
        ce.malhas.insert(n.id, v);
    }
    Ok(())
}

/// Uma linha de desigualdade: impulso `p` na direção `g`, entre `lo` e `hi`.
struct Linha {
    g: Vec<f64>,
    /// M⁻¹g já sem o que as juntas não deixam
    w: Vec<f64>,
    d: f64,
    /// velocidade mínima pedida em `g`
    alvo: f64,
    lo: f64,
    hi: f64,
    /// atrito de contato: índice da linha normal e o coeficiente
    normal: Option<(usize, f64)>,
    p: f64,
    /// mm (ou rad) até encostar; negativa se já entrou
    folga: f64,
    dono: Dono,
}

#[derive(Clone, Copy)]
enum Dono {
    Batente(Id),
    Atrito(Id),
    /// par, ponto e direção em que A empurra B
    Contato(usize, V3, V3),
}

fn soma(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn vezes(a: V3, k: f64) -> V3 {
    a.map(|x| x * k)
}
fn mv(m: &[[f64; 3]; 3], v: V3) -> V3 {
    m.map(|l| dot(l, v))
}
fn inversa(m: &[[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let (a, b, c) = (m[0], m[1], m[2]);
    let (x, y, z) = (cross(b, c), cross(c, a), cross(a, b));
    let d = dot(a, x);
    if !(d.abs() > 1e-30) {
        return None;
    }
    Some([0, 1, 2].map(|i| [x[i] / d, y[i] / d, z[i] / d]))
}

/// Massa, centro e inércia de um corpo (uma peça ou um grupo rígido) no mundo.
struct Corpo {
    m: f64,
    c: V3,
    i: [[f64; 3]; 3],
    inv: [[f64; 3]; 3],
}

fn corpo(k: usize, b: &Bodies, pl: &HashMap<Id, Placement>, massas: &HashMap<Id, Massa>, a: &Assembly) -> Result<Corpo, String> {
    let partes: Vec<(&Massa, &Placement)> = b.rel[k].iter().filter_map(|(c, _)| Some((massas.get(c)?, pl.get(c)?))).collect();
    let m: f64 = partes.iter().map(|(x, _)| x.kg).sum();
    let nome = || b.rel[k].iter().filter_map(|(c, _)| a.node(*c)).map(|n| n.name.clone()).collect::<Vec<_>>().join(", ");
    if !(m > 0.) {
        return Err(format!("{}: peça móvel sem massa", nome()));
    }
    let mut c = [0.; 3];
    for (x, p) in &partes {
        c = soma(c, vezes(p.point(x.centro), x.kg / m));
    }
    let mut i = [[0.; 3]; 3];
    for (x, p) in &partes {
        let [xx, yy, zz, xy, xz, yz] = x.inercia;
        let l = [[xx, xy, xz], [xy, yy, yz], [xz, yz, zz]];
        let d = sub(p.point(x.centro), c);
        for r in 0..3 {
            for s in 0..3 {
                let mut v = 0.;
                for (u, lu) in l.iter().enumerate() {
                    for (w, e) in lu.iter().enumerate() {
                        v += p.rot[u][r] * e * p.rot[w][s];
                    }
                }
                i[r][s] += v + x.kg * (if r == s { dot(d, d) } else { 0. } - d[r] * d[s]);
            }
        }
    }
    let inv = inversa(&i).ok_or_else(|| format!("{}: inércia nula", nome()))?;
    Ok(Corpo { m, c, i, inv })
}

/// Fatoração com escolha de pivô de A (m×m, semidefinida): L (m×r) com A ≈ L·Lᵀ.
fn posto_l(a: &[f64], m: usize) -> (Vec<f64>, usize) {
    let mut d: Vec<f64> = (0..m).map(|i| a[i * m + i]).collect();
    let mut cols: Vec<Vec<f64>> = vec![];
    for _ in 0..m {
        let Some((p, dp)) = d.iter().copied().enumerate().max_by(|x, y| x.1.total_cmp(&y.1)) else { break };
        if dp < 1e-9 {
            break;
        }
        let s = dp.sqrt();
        let mut c: Vec<f64> = (0..m).map(|i| (a[i * m + p] - cols.iter().map(|k| k[i] * k[p]).sum::<f64>()) / s).collect();
        c[p] = s;
        for i in 0..m {
            d[i] -= c[i] * c[i];
        }
        d[p] = -1.;
        cols.push(c);
    }
    let r = cols.len();
    let mut l = vec![0.; m * r];
    for (j, c) in cols.iter().enumerate() {
        for i in 0..m {
            l[i * r + j] = c[i];
        }
    }
    (l, r)
}

/// Pseudo-inversa de A pela fatoração: a solução de menor norma, mesmo com linhas repetidas.
struct Pseudo {
    l: Vec<f64>,
    m: usize,
    r: usize,
    /// Cholesky de LᵀL
    c: Vec<f64>,
}

impl Pseudo {
    fn nova(a: &[f64], m: usize) -> Pseudo {
        let (l, r) = posto_l(a, m);
        let mut c = vec![0.; r * r];
        for i in 0..r {
            for j in 0..=i {
                let mut s: f64 = (0..m).map(|k| l[k * r + i] * l[k * r + j]).sum();
                for k in 0..j {
                    s -= c[i * r + k] * c[j * r + k];
                }
                c[i * r + j] = if i == j { s.max(1e-300).sqrt() } else { s / c[j * r + j] };
            }
        }
        Pseudo { l, m, r, c }
    }
    fn chol(&self, x: &mut [f64]) {
        let (r, c) = (self.r, &self.c);
        for i in 0..r {
            for k in 0..i {
                x[i] -= c[i * r + k] * x[k];
            }
            x[i] /= c[i * r + i];
        }
        for i in (0..r).rev() {
            for k in i + 1..r {
                x[i] -= c[k * r + i] * x[k];
            }
            x[i] /= c[i * r + i];
        }
    }
    fn resolver(&self, b: &[f64]) -> Vec<f64> {
        let mut y: Vec<f64> = (0..self.r).map(|j| (0..self.m).map(|i| self.l[i * self.r + j] * b[i]).sum()).collect();
        self.chol(&mut y);
        self.chol(&mut y);
        (0..self.m).map(|i| (0..self.r).map(|j| self.l[i * self.r + j] * y[j]).sum()).collect()
    }
}

/// O sistema num instante: corpos, juntas linearizadas e a pseudo-inversa delas.
struct Sistema {
    b: Bodies,
    pl: HashMap<Id, Placement>,
    corpos: Vec<Corpo>,
    n: usize,
    /// linhas das juntas, com norma 1 em M⁻¹
    j: Vec<Vec<f64>>,
    mj: Vec<Vec<f64>>,
    /// resíduo e derivada no tempo, na mesma escala de `j`
    r: Vec<f64>,
    rt: Vec<f64>,
    per: Vec<(Id, usize, usize)>,
    ps: Pseudo,
    /// escala de cada linha de `j`
    esc: Vec<f64>,
    erro: f64,
}

fn m_inv(corpos: &[Corpo], g: &[f64]) -> Vec<f64> {
    let mut o = vec![0.; g.len()];
    for (k, c) in corpos.iter().enumerate() {
        for i in 0..3 {
            o[6 * k + i] = g[6 * k + i] / c.m;
        }
        let w = mv(&c.inv, [g[6 * k + 3], g[6 * k + 4], g[6 * k + 5]]);
        o[6 * k + 3..6 * k + 6].copy_from_slice(&w);
    }
    o
}

fn pd(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn variaveis(a: &Assembly, t: f64) -> HashMap<String, f64> {
    let mut v = a.vars();
    v.insert("t".into(), t);
    v
}

impl Sistema {
    fn novo(a: &Assembly, ce: &Cenario, t: f64, h: f64, presas: &[(Id, Grau)]) -> Result<Sistema, String> {
        let e = Escopo::tudo(a);
        let b = bodies(a);
        let nc = b.base.len();
        let n = 6 * nc;
        let (v0, vm, vp) = (variaveis(a, t), variaveis(a, t - h), variaveis(a, t + h));
        let mut x = vec![0.; n];
        let pl = place(&b, a, &x);
        let corpos = (0..nc).map(|k| corpo(k, &b, &pl, &ce.massas, a)).collect::<Result<Vec<_>, _>>()?;
        let mut per = vec![];
        let r0 = all_residuals(a, &pl, &v0, true, &mut per, &e);
        let rm = all_residuals(a, &pl, &vm, true, &mut vec![], &e);
        let rp = all_residuals(a, &pl, &vp, true, &mut vec![], &e);
        let m = r0.len();
        let mut j = vec![vec![0.; n]; m];
        for c in 0..n {
            let d = if c % 6 < 3 { 1e-3 } else { 1e-5 };
            x[c] = d;
            let p = all_residuals(a, &place(&b, a, &x), &v0, true, &mut vec![], &e);
            x[c] = -d;
            let q = all_residuals(a, &place(&b, a, &x), &v0, true, &mut vec![], &e);
            x[c] = 0.;
            for i in 0..m {
                j[i][c] = (p[i] - q[i]) / (2. * d);
            }
        }
        // o giro acima é em torno da origem da peça; a conta é no centro de massa
        for l in &mut j {
            for (k, c) in corpos.iter().enumerate() {
                let f = [l[6 * k], l[6 * k + 1], l[6 * k + 2]];
                let m = cross(sub(b.base[k].origin, c.c), f);
                for i in 0..3 {
                    l[6 * k + 3 + i] += m[i];
                }
            }
        }
        let mut s = Sistema { b, pl, corpos, n, j, mj: vec![], r: r0, rt: vec![], per, ps: Pseudo { l: vec![], m: 0, r: 0, c: vec![] }, esc: vec![], erro: 0. };
        s.erro = s.r.iter().fold(0., |m, x| x.abs().max(m));
        s.rt = rp.iter().zip(&rm).map(|(p, q)| (p - q) / (2. * h)).collect();
        for (id, g) in presas {
            let Some(jt) = a.joints.iter().find(|x| x.id == *id) else { continue };
            let Some(l) = s.linha_grau(jt, *g) else { continue };
            s.per.push((*id, s.j.len(), s.j.len() + 1));
            s.j.push(l);
            s.r.push(0.);
            s.rt.push(0.);
        }
        // cada linha fica com tamanho 1, menos a que é quase nada perto das outras da mesma junta: ela repete as
        // vizinhas e só tem ruído da derivada. Ampliada até 1, viraria uma trava que não existe
        let ws: Vec<Vec<f64>> = s.j.iter().map(|l| m_inv(&s.corpos, l)).collect();
        let tam: Vec<f64> = s.j.iter().zip(&ws).map(|(l, w)| pd(l, w).max(0.).sqrt()).collect();
        let mut piso = vec![0f64; tam.len()];
        for (_, de, ate) in &s.per {
            let maior = tam[*de..*ate].iter().copied().fold(0., f64::max);
            piso[*de..*ate].fill(maior * 1e-2);
        }
        for (i, w) in ws.into_iter().enumerate() {
            let k = tam[i].max(piso[i]);
            let k = if k > 1e-12 { 1. / k } else { 0. };
            s.j[i].iter_mut().for_each(|x| *x *= k);
            s.mj.push(w.iter().map(|x| x * k).collect());
            s.r[i] *= k;
            s.esc.push(k);
            s.rt[i] *= k;
        }
        let m = s.j.len();
        let mut aa = vec![0.; m * m];
        for i in 0..m {
            for k in 0..=i {
                let v = pd(&s.j[i], &s.mj[k]);
                aa[i * m + k] = v;
                aa[k * m + i] = v;
            }
        }
        s.ps = Pseudo::nova(&aa, m);
        Ok(s)
    }

    fn de(&self, c: Id) -> Option<usize> {
        self.b.of.get(&c).copied().flatten()
    }

    /// Soma em `g` a direção de uma força `f` no ponto `p` da peça `c`.
    fn no_ponto(&self, g: &mut [f64], c: Id, p: V3, f: V3) {
        if let Some(k) = self.de(c) {
            let m = cross(sub(p, self.corpos[k].c), f);
            for i in 0..3 {
                g[6 * k + i] += f[i];
                g[6 * k + 3 + i] += m[i];
            }
        }
    }

    fn no_giro(&self, g: &mut [f64], c: Id, w: V3) {
        if let Some(k) = self.de(c) {
            for i in 0..3 {
                g[6 * k + 3 + i] += w[i];
            }
        }
    }

    /// Direção de velocidade de um grau (rad/s ou mm/s) da junta. Só giro e curso.
    fn linha_grau(&self, j: &Joint, gr: Grau) -> Option<Vec<f64>> {
        let (pa, pb) = (self.pl.get(&j.a.comp)?, self.pl.get(&j.b.comp)?);
        let (_, za, _) = j.a.frame.world(pa);
        let (ob, _, _) = j.b.frame.world(pb);
        let mut g = vec![0.; self.n];
        match gr {
            Grau::Giro => {
                self.no_giro(&mut g, j.b.comp, za);
                self.no_giro(&mut g, j.a.comp, vezes(za, -1.));
            }
            Grau::Curso => {
                self.no_ponto(&mut g, j.b.comp, ob, za);
                self.no_ponto(&mut g, j.a.comp, ob, vezes(za, -1.));
            }
            _ => return None,
        }
        Some(g)
    }

    /// Tira de `v` o que as juntas não deixam, com o alvo `b` em cada linha; devolve os impulsos.
    fn fechar(&self, v: &mut [f64], b: &[f64]) -> Vec<f64> {
        let falta: Vec<f64> = self.j.iter().zip(b).map(|(l, b)| b - pd(l, v)).collect();
        let p = self.ps.resolver(&falta);
        for (w, p) in self.mj.iter().zip(&p) {
            for (v, w) in v.iter_mut().zip(w) {
                *v += w * p;
            }
        }
        p
    }

    fn linha(&self, g: Vec<f64>, alvo: f64, lo: f64, hi: f64, dono: Dono) -> Option<Linha> {
        let mut w = m_inv(&self.corpos, &g);
        let d0 = pd(&g, &w);
        self.fechar(&mut w, &vec![0.; self.j.len()]);
        let d = pd(&g, &w);
        // as juntas já impedem esse movimento
        (d > 1e-9 * d0.max(1e-300)).then_some(Linha { g, w, d, alvo, lo, hi, normal: None, p: 0., folga: f64::MAX, dono })
    }
}

/// Ponto da superfície e as normais das faces que passam por ele: uma no meio da face, duas numa aresta,
/// três ou mais num vértice. A peça só pode ser empurrada ali numa direção entre elas.
struct Amostra {
    p: V3,
    n: Vec<V3>,
}

/// Aresta viva: as pontas e as normais dos dois lados.
struct Viva {
    a: V3,
    b: V3,
    n: Vec<V3>,
}

/// Folga da direção do toque em volta das normais: a malha de uma face curva é facetada.
const SENO: f64 = 0.17;

/// `d` cabe entre as normais `n` (é uma soma delas com pesos positivos)?
fn entre_normais(d: V3, n: &[V3]) -> bool {
    let mut c = [0f64; 8];
    let n = &n[..n.len().min(8)];
    let mut r = d;
    for _ in 0..if n.len() == 1 { 1 } else { 40 } {
        for (c, n) in c.iter_mut().zip(n) {
            let novo = (*c + dot(r, *n)).max(0.);
            r = sub(r, vezes(*n, novo - *c));
            *c = novo;
        }
        if norm(r) < SENO {
            return true;
        }
    }
    norm(r) < SENO
}

type Chave = [i64; 3];

fn chave(p: V3) -> Chave {
    p.map(|x| (x * 1e3).round() as i64)
}

/// Pontos das arestas de cada triângulo, a cada `passo` mm, e as arestas vivas.
fn amostras(m: &MalhaContato, passo: f64) -> (Vec<Amostra>, Vec<Viva>) {
    let (mut vert, mut arestas): (HashMap<Chave, (V3, Vec<V3>)>, HashMap<[Chave; 2], (V3, V3, Vec<V3>)>) = Default::default();
    let junta = |l: &mut Vec<V3>, n: V3| {
        if l.iter().all(|x| dot(*x, n) < 0.9999) {
            l.push(n);
        }
    };
    for t in &m.t {
        let [Some(a), Some(b), Some(c)] = t.map(|i| m.v.get(i as usize).copied()) else { continue };
        let n = cross(sub(b, a), sub(c, a));
        if norm(n) < 1e-9 {
            continue;
        }
        let n = unit(n);
        for (p, q) in [(a, b), (b, c), (c, a)] {
            junta(&mut vert.entry(chave(p)).or_insert_with(|| (p, vec![])).1, n);
            let (x, y) = (chave(p), chave(q));
            junta(&mut arestas.entry(if x < y { [x, y] } else { [y, x] }).or_insert_with(|| (p, q, vec![])).2, n);
        }
    }
    let mut o: Vec<Amostra> = vert.into_values().map(|(p, n)| Amostra { p, n }).collect();
    let mut vivas = vec![];
    for (p, q, n) in arestas.into_values() {
        let k = (norm(sub(q, p)) / passo).ceil().clamp(1., 2000.) as usize;
        o.extend((1..k).map(|s| Amostra { p: soma(p, vezes(sub(q, p), s as f64 / k as f64)), n: n.clone() }));
        if n.len() > 1 && dot(n[0], n[1]) < 0.94 {
            vivas.push(Viva { a: p, b: q, n });
        }
    }
    (o, vivas)
}

/// Ponto do triângulo mais perto de `p`.
pub(crate) fn mais_perto(p: V3, a: V3, b: V3, c: V3) -> V3 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let n = cross(ab, ac);
    let nn = dot(n, n);
    if nn > 1e-24 {
        let v = dot(cross(ap, ac), n) / nn;
        let w = dot(cross(ab, ap), n) / nn;
        if v >= 0. && w >= 0. && v + w <= 1. {
            return soma(a, soma(vezes(ab, v), vezes(ac, w)));
        }
    }
    let seg = |p0: V3, p1: V3| {
        let e = sub(p1, p0);
        soma(p0, vezes(e, (dot(sub(p, p0), e) / dot(e, e).max(1e-30)).clamp(0., 1.)))
    };
    [seg(a, b), seg(b, c), seg(c, a)].into_iter().min_by(|x, y| norm(sub(p, *x)).total_cmp(&norm(sub(p, *y)))).unwrap_or(a)
}

/// O que o contato precisa de uma peça, feito uma vez só.
struct Pele {
    /// em ordem no eixo mais comprido, para achar depressa as que estão perto
    pontos: Vec<Amostra>,
    vivas: Vec<Viva>,
    eixo: usize,
    /// quinas da caixa da peça, no referencial dela
    quinas: [V3; 8],
}

impl Pele {
    fn nova(m: &MalhaContato) -> Pele {
        let c = caixa(&m.v, |p| p, 0.);
        let eixo = (0..3).max_by(|a, b| (c[1][*a] - c[0][*a]).total_cmp(&(c[1][*b] - c[0][*b]))).unwrap_or(0);
        let (mut pontos, mut vivas) = amostras(m, 1.5);
        // a ordem não pode depender do mapa: a mesma conta dá sempre o mesmo resultado
        let ordem = |a: V3, b: V3| a[eixo].total_cmp(&b[eixo]).then(a[0].total_cmp(&b[0])).then(a[1].total_cmp(&b[1])).then(a[2].total_cmp(&b[2]));
        pontos.sort_by(|a, b| ordem(a.p, b.p));
        vivas.sort_by(|x, y| ordem(soma(x.a, x.b), soma(y.a, y.b)));
        Pele { pontos, vivas, eixo, quinas: std::array::from_fn(|i| std::array::from_fn(|k| c[i >> k & 1][k])) }
    }

    fn entre(&self, c: &[V3; 2]) -> &[Amostra] {
        let i = self.pontos.partition_point(|p| p.p[self.eixo] < c[0][self.eixo]);
        let j = self.pontos.partition_point(|p| p.p[self.eixo] <= c[1][self.eixo]);
        &self.pontos[i..j.max(i)]
    }
}

/// Caixa dos pontos `v` levados por `f`, com folga.
fn caixa(v: &[V3], f: impl Fn(V3) -> V3, folga: f64) -> [V3; 2] {
    let mut c = [[f64::MAX; 3], [f64::MIN; 3]];
    for p in v.iter().map(|p| f(*p)) {
        for i in 0..3 {
            c[0][i] = c[0][i].min(p[i] - folga);
            c[1][i] = c[1][i].max(p[i] + folga);
        }
    }
    c
}

/// Toques dos pontos de P contra as faces de Q: (ponto no mundo, normal que sai de Q, folga).
fn toques(lp: &Pele, pp: &Placement, lq: &Pele, mq: &MalhaContato, pq: &Placement, margem: f64, out: &mut Vec<(V3, V3, f64)>) {
    // cada lado só olha o pedaço que cabe na caixa do outro
    let cq = caixa(&lq.quinas, |p| pp.to_local(pq.point(p)), margem);
    let cp = caixa(&lp.quinas, |p| pq.to_local(pp.point(p)), margem);
    let dentro = |p: &V3, c: &[V3; 2]| (0..3).all(|i| p[i] >= c[0][i] && p[i] <= c[1][i]);
    let perto: Vec<(V3, Vec<V3>)> =
        lp.entre(&cq).iter().filter(|p| dentro(&p.p, &cq)).map(|a| (pq.to_local(pp.point(a.p)), a)).filter(|p| dentro(&p.0, &cp)).map(|(p, a)| (p, a.n.iter().map(|n| pq.dir_to_local(pp.dir(*n))).collect())).collect();
    if perto.is_empty() {
        return;
    }
    let tri: Vec<[V3; 3]> = mq
        .t
        .iter()
        .filter_map(|t| Some([*mq.v.get(t[0] as usize)?, *mq.v.get(t[1] as usize)?, *mq.v.get(t[2] as usize)?]))
        // a caixa das duas tem de se cruzar em cada eixo
        .filter(|t| (0..3).all(|i| t.iter().any(|p| p[i] <= cp[1][i]) && t.iter().any(|p| p[i] >= cp[0][i])))
        .collect();
    for (p, np) in perto {
        let mut melhor: Option<(f64, V3, V3, f64)> = None;
        for t in &tri {
            let q = mais_perto(p, t[0], t[1], t[2]);
            let nt = unit(cross(sub(t[1], t[0]), sub(t[2], t[0])));
            let e = sub(p, q);
            let (d, lado) = (norm(e), dot(e, nt));
            // na aresta comum a duas faces vale a que o ponto enxerga mais de frente
            let troca = melhor.is_none_or(|(m, _, _, l)| d < m - 1e-9 || (d < m + 1e-9 && lado.abs() > l.abs()));
            if troca {
                melhor = Some((d, q, nt, lado));
            }
        }
        let Some((d, q, _, lado)) = melhor else { continue };
        if d > margem.max(3.) {
            continue;
        }
        let (q, n, folga) = if lado >= 0. && d > 1e-6 {
            (q, vezes(sub(p, q), 1. / d), d)
        } else {
            // já entrou um pouco: sai pela face mais perto entre as que a superfície de P aceita. A mais
            // perto de todas pode ser a do lado, e daria um choque de frente que não existe
            let sai = tri.iter().filter_map(|t| {
                let nt = unit(cross(sub(t[1], t[0]), sub(t[2], t[0])));
                let q = mais_perto(p, t[0], t[1], t[2]);
                let d = norm(sub(p, q));
                (d <= 3. && (d < 1e-6 || dot(sub(q, p), nt) > 0.99 * d) && entre_normais(vezes(nt, -1.), &np)).then_some((q, nt, -d))
            });
            let Some(m) = sai.max_by(|a, b| a.2.total_cmp(&b.2)) else { continue };
            m
        };
        // a face do ponto tem de estar virada para Q: um ponto do meio de um plano não é quina
        if folga > margem || !entre_normais(vezes(n, -1.), &np) {
            continue;
        }
        out.push((pq.point(q), pq.dir(n), folga));
    }
}

/// Toques de quina com quina: duas arestas vivas que se cruzam. A normal é perpendicular às duas.
fn quinas(lp: &Pele, pp: &Placement, lq: &Pele, pq: &Placement, margem: f64, out: &mut Vec<(V3, V3, f64)>) {
    let cq = caixa(&lq.quinas, |p| pp.to_local(pq.point(p)), margem);
    let cp = caixa(&lp.quinas, |p| pq.to_local(pp.point(p)), margem);
    let cruza = |v: &Viva, c: &[V3; 2]| (0..3).all(|i| v.a[i].min(v.b[i]) <= c[1][i] && v.a[i].max(v.b[i]) >= c[0][i]);
    let la: Vec<(V3, V3, &Viva)> = lp.vivas.iter().filter(|v| cruza(v, &cq)).map(|v| (pq.to_local(pp.point(v.a)), pq.to_local(pp.point(v.b)), v)).collect();
    let lb: Vec<&Viva> = lq.vivas.iter().filter(|v| cruza(v, &cp)).collect();
    for (a, b, v) in la {
        let np: Vec<V3> = v.n.iter().map(|n| pq.dir_to_local(pp.dir(*n))).collect();
        let u = sub(b, a);
        for w in &lb {
            let (t, r) = (sub(w.b, w.a), sub(a, w.a));
            let c = cross(u, t);
            let cc = dot(c, c);
            // quase paralelas: os pontos das faces já cuidam
            if cc < 0.01 * dot(u, u) * dot(t, t) {
                continue;
            }
            let (x, y) = (dot(cross(t, r), c) / cc, dot(cross(u, r), c) / cc);
            if !(0. ..=1.).contains(&x) || !(0. ..=1.).contains(&y) {
                continue;
            }
            let (p, q) = (soma(a, vezes(u, x)), soma(w.a, vezes(t, y)));
            let c = unit(c);
            for n in [c, vezes(c, -1.)] {
                let folga = dot(sub(p, q), n);
                if folga <= margem && folga > -3. && entre_normais(n, &w.n) && entre_normais(vezes(n, -1.), &np) {
                    out.push((pq.point(q), pq.dir(n), folga));
                }
            }
        }
    }
}

/// Até quantos pontos de um par entram na conta.
const PONTOS: usize = 10;

/// Fica com o toque mais fundo e, depois, com os mais afastados dos já escolhidos (ou de outra face):
/// pontos amontoados num lado só não seguram a peça de pé.
fn escolher(v: Vec<(V3, V3, f64)>) -> Vec<(V3, V3, f64)> {
    let Some(k) = (0..v.len()).min_by(|a, b| v[*a].2.total_cmp(&v[*b].2)) else { return vec![] };
    let mut o = vec![v[k]];
    let longe = |a: &(V3, V3, f64), b: &(V3, V3, f64)| norm(sub(a.0, b.0)) + 50. * (1. - dot(a.1, b.1)) - 20. * a.2.max(0.);
    let mut d: Vec<f64> = v.iter().map(|x| longe(x, &v[k])).collect();
    while o.len() < PONTOS {
        let Some(k) = (0..v.len()).max_by(|a, b| d[*a].total_cmp(&d[*b])) else { break };
        if d[k] < 0.5 {
            break;
        }
        o.push(v[k]);
        d.iter_mut().zip(&v).for_each(|(d, x)| *d = d.min(longe(x, &v[k])));
    }
    o
}

struct Passo {
    p_juntas: Vec<f64>,
    linhas: Vec<Linha>,
    /// torque ou força aplicada em cada junta, por coordenada (sem multiplicar pelo passo)
    aplicados: Vec<(Id, Vec<f64>)>,
    /// velocidade que só acerta a posição: separa o que entrou um pouco, sem virar movimento nem força
    acerto: Vec<f64>,
}

fn num(f: &str, v: &HashMap<String, f64>) -> Result<f64, String> {
    expr::eval_str(f, v).map_err(|e| format!("{f}: {e}"))
}

/// Forças aplicadas, em mN e µN·m por coordenada.
fn forcas(a: &Assembly, ce: &Cenario, s: &Sistema, v: &[f64], t: f64) -> Result<(Vec<f64>, Vec<(Id, Vec<f64>)>), String> {
    let mut q = vec![0.; s.n];
    let mut aplicados = vec![];
    for (k, c) in s.corpos.iter().enumerate() {
        let w = [v[6 * k + 3], v[6 * k + 4], v[6 * k + 5]];
        let giro = cross(w, mv(&c.i, w));
        for i in 0..3 {
            q[6 * k + i] += c.m * ce.gravidade[i];
            q[6 * k + 3 + i] -= giro[i];
        }
    }
    let base = variaveis(a, t);
    for f in &ce.forcas {
        let Some(p) = s.pl.get(&f.comp) else { continue };
        let mut n = [0.; 3];
        for i in 0..3 {
            n[i] = num(&f.forca[i], &base)? * 1e3;
        }
        s.no_ponto(&mut q, f.comp, p.point(f.ponto), n);
    }
    for f in &ce.esforcos {
        let Some(j) = a.joints.iter().find(|j| j.id == f.junta) else { continue };
        let Some(g) = s.linha_grau(j, f.grau) else { return Err(format!("{}: esforço só em giro ou curso", j.name)) };
        let e = f.grau == Grau::Giro;
        let mut x = base.clone();
        x.insert("q".into(), posicao(j, f.grau, &s.pl));
        x.insert("v".into(), if e { pd(&g, v).to_degrees() } else { pd(&g, v) });
        let k = num(&f.formula, &x)? * if e { 1e6 } else { 1e3 };
        q.iter_mut().zip(&g).for_each(|(q, g)| *q += g * k);
        aplicados.push((j.id, g.iter().map(|g| g * k).collect()));
    }
    Ok((q, aplicados))
}

/// Posição do grau, com as voltas quando é giro.
fn posicao(j: &Joint, g: Grau, pl: &HashMap<Id, Placement>) -> f64 {
    let (Some(pa), Some(pb)) = (pl.get(&j.a.comp), pl.get(&j.b.comp)) else { return 0. };
    let m = medir_grau(j, g, pa, pb);
    if g == Grau::Giro {
        crate::kin::desenrolar(j.giro, m)
    } else {
        m
    }
}

/// Fração do que entrou na peça que é corrigida por passo, sem dar tranco.
const EMPURRA: f64 = 0.2;

/// Acha a velocidade no fim do passo: forças, juntas, batentes, contatos e atrito.
fn passo(a: &Assembly, ce: &Cenario, s: &Sistema, v: &mut Vec<f64>, t: f64, h: f64, antes: &HashMap<Id, EstadoJunta>, peles: &HashMap<Id, Pele>) -> Result<Passo, String> {
    let v0 = v.clone();
    let (q, aplicados) = forcas(a, ce, s, v, t)?;
    for (v, dv) in v.iter_mut().zip(m_inv(&s.corpos, &q)) {
        *v += dv * h;
    }
    let alvo: Vec<f64> = s.rt.iter().map(|x| -x).collect();
    let mut p_juntas = s.fechar(v, &alvo);
    let mut ls: Vec<Linha> = vec![];
    for j in a.joints.iter().filter(|j| !j.suppressed) {
        for g in [Grau::Giro, Grau::Curso] {
            if !j.kind.graus().contains(&g) {
                continue;
            }
            let (f, x) = (j.limites.faixa(g), posicao(j, g, &s.pl));
            let k = if g == Grau::Giro { std::f64::consts::PI / 180. } else { 1. };
            for (lim, sinal) in [(f.min, 1.), (f.max, -1.)] {
                if !lim.ligado {
                    continue;
                }
                let folga = (x - lim.valor) * sinal * k;
                let Some(l) = s.linha_grau(j, g) else { continue };
                let l: Vec<f64> = l.iter().map(|e| e * sinal).collect();
                // longe do batente a linha não teria efeito neste passo
                if folga > (pd(&l, v).abs() + pd(&l, &v0).abs()) * h * 4. + 1e-3 {
                    continue;
                }
                if let Some(l) = s.linha(l, -folga.max(0.) / h, 0., f64::MAX, Dono::Batente(j.id)) {
                    ls.push(Linha { folga, ..l });
                }
            }
        }
    }
    for at in &ce.atritos {
        let Some(j) = a.joints.iter().find(|j| j.id == at.junta && !j.suppressed) else { continue };
        let e = antes.get(&j.id).copied().unwrap_or_default();
        let Some(pa) = s.pl.get(&j.a.comp) else { continue };
        let z = j.a.frame.world(pa).1;
        let axial = dot(e.forca, z).abs();
        let radial = norm(sub(e.forca, vezes(z, dot(e.forca, z))));
        // força normal e distância que a superfície escorrega por unidade do grau
        let (g, limite) = match &j.kind {
            JointKind::Prismatic => (Grau::Curso, at.mi * radial * 1e3),
            JointKind::Screw { pitch } => {
                // rampa de avanço `passo`: a normal é inclinada, e o caminho por radiano também
                let tan = num(pitch, &variaveis(a, t))? / (std::f64::consts::TAU * at.raio.max(1e-9));
                (Grau::Giro, at.mi * at.raio * (axial * (1. + tan * tan) + radial) * 1e3)
            }
            _ if j.kind.graus().contains(&Grau::Giro) => (Grau::Giro, at.mi * at.raio * (axial + radial) * 1e3),
            _ => continue,
        };
        let Some(l) = s.linha_grau(j, g) else { continue };
        let vel = pd(&l, v);
        let dono = Dono::Atrito(j.id);
        ls.push(match s.linha(l.clone(), 0., -limite * h, limite * h, dono) {
            Some(l) => l,
            // um motor manda neste movimento: o atrito não muda a velocidade, mas pesa no motor e nas juntas
            None => {
                let p = -(vel / 1e-2).clamp(-1., 1.) * limite * h;
                Linha { w: vec![0.; s.n], g: l, d: 1., alvo: 0., lo: p, hi: p, normal: None, p: 0., folga: f64::MAX, dono: Dono::Atrito(j.id) }
            }
        });
    }
    for (ic, c) in ce.contatos.iter().enumerate() {
        let (ka, kb) = (s.de(c.a), s.de(c.b));
        if ka == kb {
            continue;
        }
        let (Some(ma), Some(mb), Some(pa), Some(pb)) = (ce.malhas.get(&c.a), ce.malhas.get(&c.b), s.pl.get(&c.a), s.pl.get(&c.b)) else { continue };
        let rapido = |k: Option<usize>| k.map_or(0., |k| norm([v[6 * k], v[6 * k + 1], v[6 * k + 2]]) + norm([v[6 * k + 3], v[6 * k + 4], v[6 * k + 5]]) * 100.);
        let margem = (0.3 + 2. * h * (rapido(ka) + rapido(kb))).min(5.);
        let mut ts = vec![];
        toques(&peles[&c.b], pb, &peles[&c.a], ma, pa, margem, &mut ts);
        quinas(&peles[&c.b], pb, &peles[&c.a], pa, margem, &mut ts);
        let mut inv = vec![];
        toques(&peles[&c.a], pa, &peles[&c.b], mb, pb, margem, &mut inv);
        ts.extend(inv.into_iter().map(|(p, n, d)| (p, vezes(n, -1.), d)));
        for (p, n, folga) in escolher(ts) {
            let dir = |d: V3| {
                let mut g = vec![0.; s.n];
                s.no_ponto(&mut g, c.b, p, d);
                s.no_ponto(&mut g, c.a, p, vezes(d, -1.));
                g
            };
            let g = dir(n);
            let chega = pd(&g, &v0);
            let mut alvo = -folga.max(0.) / h;
            if chega < -20. && folga < -chega * h {
                alvo = alvo.max(-c.restituicao * chega);
            }
            let Some(l) = s.linha(g, alvo, 0., f64::MAX, Dono::Contato(ic, p, n)) else { continue };
            let i = ls.len();
            ls.push(Linha { folga, ..l });
            if c.atrito > 0. {
                let u = unit(cross(n, if n[0].abs() < 0.8 { [1., 0., 0.] } else { [0., 1., 0.] }));
                for d in [u, cross(n, u)] {
                    if let Some(mut l) = s.linha(dir(d), 0., 0., 0., Dono::Contato(ic, p, d)) {
                        l.normal = Some((i, c.atrito));
                        ls.push(l);
                    }
                }
            }
        }
    }
    // primeiro os toques do mesmo par dividem o empurrão por igual: numa face encostada na outra a divisão
    // não é única, e resolver um de cada vez poria tudo no primeiro ponto
    for ic in 0..ce.contatos.len() {
        let l: Vec<usize> = (0..ls.len()).filter(|i| ls[*i].normal.is_none() && matches!(ls[*i].dono, Dono::Contato(c, ..) if c == ic)).collect();
        if l.len() < 2 {
            continue;
        }
        for _ in 0..30 {
            let dp: Vec<f64> = l.iter().map(|i| (ls[*i].p + (ls[*i].alvo - pd(&ls[*i].g, v)) / ls[*i].d / l.len() as f64).max(0.) - ls[*i].p).collect();
            for (i, dp) in l.iter().zip(dp) {
                ls[*i].p += dp;
                v.iter_mut().zip(&ls[*i].w).for_each(|(v, w)| *v += w * dp);
            }
        }
    }
    // o limite do atrito fica fixo enquanto as linhas se resolvem e só depois segue a força normal nova. Com o
    // limite preso o problema é convexo, e nenhuma rodada cria energia; soltar os dois juntos faz normal e
    // atrito se alimentarem um ao outro quando a peça emperra
    let limites = |ls: &[Linha]| ls.iter().map(|l| l.normal.map_or(0., |(k, mi)| mi * ls[k].p)).collect::<Vec<f64>>();
    let com_atrito = ls.iter().any(|l| l.normal.is_some());
    let mut lim = limites(&ls);
    for volta in 0..if com_atrito { 40 } else { 1 } {
        for _ in 0..if com_atrito { 100 } else { 400 } {
            let mut maior = 0f64;
            for (l, lim) in ls.iter_mut().zip(&lim) {
                let (lo, hi) = if l.normal.is_some() { (-lim, *lim) } else { (l.lo, l.hi) };
                let p = (l.p + (l.alvo - pd(&l.g, v)) / l.d).clamp(lo, hi);
                let dp = p - l.p;
                l.p = p;
                v.iter_mut().zip(&l.w).for_each(|(v, w)| *v += w * dp);
                maior = maior.max((dp * l.d).abs() / (1. + l.alvo.abs()));
            }
            if maior < 1e-9 {
                break;
            }
        }
        let novo = limites(&ls);
        let muda = novo.iter().zip(&lim).map(|(a, b)| (a - b).abs()).fold(0., f64::max);
        if !com_atrito || muda <= 1e-7 * novo.iter().copied().fold(0., f64::max) {
            break;
        }
        // as últimas voltas andam pela metade, para o caso que fica pulando entre dois valores
        let k = if volta < 15 { 1. } else { 0.5 };
        lim.iter_mut().zip(&novo).for_each(|(l, n)| *l += (n - *l) * k);
    }
    // impulso total das juntas: o que faltou às forças e linhas para dar a velocidade final
    if !ls.is_empty() {
        let mut livre = v0;
        for (x, dv) in livre.iter_mut().zip(m_inv(&s.corpos, &q)) {
            *x += dv * h;
        }
        for l in &ls {
            let w = m_inv(&s.corpos, &l.g);
            livre.iter_mut().zip(&w).for_each(|(x, w)| *x += w * l.p);
        }
        p_juntas = s.fechar(&mut livre, &alvo);
        *v = livre;
    }
    // o que já entrou sai devagar, sem mexer na velocidade: se dois apoios discordam, a peça fica entre os
    // dois em vez de receber um empurrão sem limite
    let mut acerto = vec![0.; s.n];
    if ls.iter().any(|l| l.folga < 0.) {
        let mut p = vec![0f64; ls.len()];
        for _ in 0..60 {
            for (l, p) in ls.iter().zip(&mut p).filter(|(l, _)| l.folga < f64::MAX) {
                let alvo = if l.folga < 0. { (-EMPURRA * l.folga / h).min(50.) } else { -l.folga / h - pd(&l.g, v) };
                let novo = (*p + (alvo - pd(&l.g, &acerto) - 0.01 * l.d * *p) / (1.01 * l.d)).max(0.);
                acerto.iter_mut().zip(&l.w).for_each(|(v, w)| *v += w * (novo - *p));
                *p = novo;
            }
        }
    }
    Ok(Passo { p_juntas, linhas: ls, aplicados, acerto })
}

fn estado(a: &Assembly, s: &Sistema, v: &[f64], p: &Passo, h: f64) -> (HashMap<Id, EstadoJunta>, Vec<(usize, V3, V3)>) {
    let mut js = HashMap::new();
    for j in a.joints.iter().filter(|j| !j.suppressed) {
        let (Some(pa), Some(pb)) = (s.pl.get(&j.a.comp), s.pl.get(&j.b.comp)) else { continue };
        let mut e = EstadoJunta { giro: posicao(j, Grau::Giro, &s.pl), curso: medir_grau(j, Grau::Curso, pa, pb), ..Default::default() };
        e.vel_giro = s.linha_grau(j, Grau::Giro).map_or(0., |g| pd(&g, v)).to_degrees();
        e.vel_curso = s.linha_grau(j, Grau::Curso).map_or(0., |g| pd(&g, v));
        // força das linhas da junta na peça B (ou o contrário da que fazem na A)
        let (lado, sinal) = match (s.de(j.b.comp), s.de(j.a.comp)) {
            (Some(k), _) => (Some(k), 1.),
            (_, k) => (k, -1.),
        };
        let Some(k) = lado else { continue };
        let (mut f, mut m) = ([0.; 3], [0.; 3]);
        for (_, i0, i1) in s.per.iter().filter(|x| x.0 == j.id) {
            for i in *i0..*i1 {
                for c in 0..3 {
                    f[c] += s.j[i][6 * k + c] * p.p_juntas[i] / h * sinal;
                    m[c] += s.j[i][6 * k + 3 + c] * p.p_juntas[i] / h * sinal;
                }
            }
        }
        let (o, _, _) = j.b.frame.world(pb);
        let z = j.a.frame.world(pa).1;
        m = soma(m, cross(sub(s.corpos[k].c, o), f));
        e.forca = vezes(f, 1e-3);
        e.momento = vezes(m, 1e-6);
        let passo_mm = match &j.kind {
            JointKind::Screw { pitch } => num(pitch, &variaveis(a, 0.)).unwrap_or(0.),
            _ => 0.,
        };
        e.comando = match j.kind {
            JointKind::Prismatic => dot(e.forca, z),
            _ => dot(e.momento, z) + dot(e.forca, z) * passo_mm / std::f64::consts::TAU * 1e-3,
        };
        for l in &p.linhas {
            if matches!(l.dono, Dono::Batente(id) if id == j.id) {
                let g = if j.kind.graus().contains(&Grau::Giro) { Grau::Giro } else { Grau::Curso };
                let sg = s.linha_grau(j, g).map_or(1., |x| pd(&x, &l.g).signum());
                e.batente += sg * l.p / h * if g == Grau::Giro { 1e-6 } else { 1e-3 };
            }
        }
        js.insert(j.id, e);
    }
    let mut cs: Vec<(usize, V3, V3)> = vec![];
    for l in &p.linhas {
        if let Dono::Contato(i, pt, dir) = l.dono {
            cs.push((i, pt, vezes(dir, l.p / h * 1e-3)));
        }
    }
    (js, cs)
}

fn preparar(a: &Assembly, ce: &Cenario) -> Result<HashMap<Id, Pele>, String> {
    if !(ce.passo > 0. && ce.passo <= 0.02) {
        return Err("o passo vai de 0 a 0,02 s".into());
    }
    for c in &ce.contatos {
        for id in [c.a, c.b] {
            if ce.malhas.get(&id).is_none_or(|m| m.t.is_empty()) {
                return Err(format!("{}: sem malha para o contato", a.node(id).map_or("?", |n| &n.name)));
            }
        }
    }
    let ids: HashSet<Id> = ce.contatos.iter().flat_map(|c| [c.a, c.b]).collect();
    Ok(ids.into_iter().map(|i| (i, Pele::nova(&ce.malhas[&i]))).collect())
}

/// Energia de movimento, em J.
fn energia(s: &Sistema, v: &[f64]) -> f64 {
    s.corpos
        .iter()
        .zip(v.chunks_exact(6))
        .map(|(c, v)| {
            let (l, w) = ([v[0], v[1], v[2]], [v[3], v[4], v[5]]);
            (c.m * dot(l, l) + dot(w, mv(&c.i, w))) / 2e6
        })
        .sum()
}

fn montar(a: &Assembly, ce: &Cenario, s: &Sistema, v: &[f64], p: &Passo, t: f64, h: f64) -> (Instante, HashMap<Id, EstadoJunta>) {
    let (juntas, cs) = estado(a, s, v, p, h);
    let mut contatos = vec![];
    for (i, c) in ce.contatos.iter().enumerate() {
        let (mut f, mut o, mut peso) = ([0.; 3], [0.; 3], 0.);
        for (_, pt, fi) in cs.iter().filter(|x| x.0 == i) {
            let k = norm(*fi);
            f = soma(f, *fi);
            o = soma(o, vezes(*pt, k));
            peso += k;
        }
        if peso > 0. {
            contatos.push(EstadoContato { a: c.a, b: c.b, ponto: vezes(o, 1. / peso), forca: f });
        }
    }
    let mut u = 0.;
    for c in &s.corpos {
        u -= c.m * dot(ce.gravidade, c.c);
    }
    (Instante { t, lugares: s.pl.clone(), juntas: juntas.clone(), contatos, cinetica: energia(s, v), potencial: u * 1e-6, erro: s.erro, choque: false, pecas: HashMap::new() }, juntas)
}

/// O que age em cada peça neste passo. `antes` e `depois` são as velocidades nas pontas do passo `h`.
fn nas_pecas(a: &Assembly, ce: &Cenario, s: &Sistema, p: &Passo, i: &Instante, antes: &[f64], depois: &[f64], h: f64, parte: f64) -> HashMap<Id, NaPeca> {
    let v3 = |v: &[f64], k: usize| [v[k], v[k + 1], v[k + 2]];
    let mut o: HashMap<Id, NaPeca> = HashMap::new();
    for n in &a.nodes {
        let mut x = NaPeca::default();
        if let Some(k) = s.de(n.id) {
            let d = |i: usize| vezes(sub(v3(depois, i), v3(antes, i)), 1. / (h * parte));
            x = NaPeca { centro: s.corpos[k].c, giro: vezes(soma(v3(antes, 6 * k + 3), v3(depois, 6 * k + 3)), 0.5), aceleracao: d(6 * k), acel_giro: d(6 * k + 3), puxoes: vec![] };
        }
        o.insert(n.id, x);
    }
    for j in a.joints.iter().filter(|j| !j.suppressed) {
        // tudo o que a junta passa: as reações dela, o batente, o atrito e o torque aplicado
        let mut g = vec![0.; s.n];
        let mut mais = |l: &[f64], k: f64| g.iter_mut().zip(l).for_each(|(g, l)| *g += l * k);
        for (_, i0, i1) in s.per.iter().filter(|x| x.0 == j.id) {
            (*i0..*i1).for_each(|i| mais(&s.j[i], p.p_juntas[i] / h));
        }
        for l in &p.linhas {
            if matches!(l.dono, Dono::Batente(id) | Dono::Atrito(id) if id == j.id) {
                mais(&l.g, l.p / h);
            }
        }
        p.aplicados.iter().filter(|x| x.0 == j.id).for_each(|x| mais(&x.1, 1.));
        let (ka, kb) = (s.de(j.a.comp), s.de(j.b.comp));
        let Some(pb) = s.pl.get(&j.b.comp).filter(|_| ka != kb) else { continue };
        let ponto = j.b.frame.world(pb).0;
        let Some((k, sinal)) = kb.map(|k| (k, 1.)).or(ka.map(|k| (k, -1.))) else { continue };
        let f = v3(&g, 6 * k);
        let m = soma(v3(&g, 6 * k + 3), cross(sub(s.corpos[k].c, ponto), f));
        for (id, sinal) in [(j.b.comp, sinal), (j.a.comp, -sinal)] {
            if let Some(x) = o.get_mut(&id) {
                x.puxoes.push(Puxao { origem: Origem::Junta(j.id), ponto, forca: vezes(f, sinal * 1e-3), momento: vezes(m, sinal * 1e-6) });
            }
        }
    }
    for (n, c) in ce.contatos.iter().enumerate() {
        let Some(e) = i.contatos.iter().find(|e| e.a == c.a && e.b == c.b) else { continue };
        for (id, sinal) in [(c.b, 1.), (c.a, -1.)] {
            if let Some(x) = o.get_mut(&id) {
                x.puxoes.push(Puxao { origem: Origem::Contato(n), ponto: e.ponto, forca: vezes(e.forca, sinal), momento: [0.; 3] });
            }
        }
    }
    let base = variaveis(a, i.t);
    for (n, f) in ce.forcas.iter().enumerate() {
        let (Some(x), Some(pl)) = (o.get_mut(&f.comp), s.pl.get(&f.comp)) else { continue };
        let v = [0, 1, 2].map(|i| num(&f.forca[i], &base).unwrap_or(0.));
        x.puxoes.push(Puxao { origem: Origem::Forca(n), ponto: pl.point(f.ponto), forca: v, momento: [0.; 3] });
    }
    o
}

/// Onde cada peça fica depois do deslocamento `dx` (centro e giro de cada corpo).
fn levados(s: &Sistema, dx: &[f64]) -> HashMap<Id, Placement> {
    let mut pl = s.pl.clone();
    for (id, k) in s.b.of.iter() {
        let (Some(k), Some(p)) = (k, pl.get_mut(id)) else { continue };
        let q = &dx[6 * k..6 * k + 6];
        *p = p.moved([q[0], q[1], q[2]], [q[3], q[4], q[5]], s.corpos[*k].c);
    }
    pl
}

/// Anda um passo e acerta a velocidade para as juntas estarem fechadas na chegada, com os impulsos na
/// direção que elas tinham na partida (SHAKE): é o que dá a força centrípeta e segura a energia.
fn andar(a: &mut Assembly, s: &Sistema, v: &mut [f64], acerto: &[f64], t: f64, h: f64) -> Vec<f64> {
    let (e, vars) = (Escopo::tudo(a), variaveis(a, t + h));
    let mut p = vec![0.; s.j.len()];
    let mut pl = HashMap::new();
    for _ in 0..6 {
        let dx: Vec<f64> = v.iter().zip(acerto).map(|(x, y)| (x + y) * h).collect();
        pl = levados(s, &dx);
        let r = all_residuals(a, &pl, &vars, true, &mut vec![], &e);
        if r.iter().all(|x| x.abs() < 1e-9) {
            break;
        }
        let falta: Vec<f64> = r.iter().zip(&s.esc).map(|(r, k)| -r * k / h).collect();
        let dp = s.ps.resolver(&falta);
        for ((w, d), p) in s.mj.iter().zip(&dp).zip(&mut p) {
            *p += d;
            v.iter_mut().zip(w).for_each(|(v, w)| *v += w * d);
        }
    }
    for n in a.nodes.iter_mut() {
        if let (Some(p), Some(Some(_))) = (pl.get(&n.id), s.b.of.get(&n.id)) {
            n.placement = *p;
        }
    }
    p
}

/// Deixa os eixos de cada peça unitários e perpendiculares: milhares de giros somam erro.
fn endireitar(a: &mut Assembly) {
    for n in a.nodes.iter_mut().filter(|n| !n.fixed) {
        let x = unit(n.placement.rot[0]);
        let y = n.placement.rot[1];
        let y = unit(sub(y, vezes(x, dot(x, y))));
        n.placement.rot = [x, y, cross(x, y)];
    }
}

/// Simula `duracao` segundos com as forças do cenário, guardando `quadros` + 1 instantes. A montagem não
/// muda. `seguir` devolve `false` para parar no meio.
pub fn simular(a: &Assembly, ce: &Cenario, duracao: f64, quadros: usize, mut seguir: impl FnMut(f64) -> bool) -> Result<Resultado, String> {
    if !(duracao > 0. && duracao <= 600.) {
        return Err("a duração vai de 0 a 600 s".into());
    }
    let mut a = a.clone();
    let peles = preparar(&a, ce)?;
    let quadros = quadros.max(1);
    let por = (duracao / quadros as f64 / ce.passo).ceil().max(1.) as usize;
    let h = duracao / quadros as f64 / por as f64;
    let mut out = Resultado::default();
    let mut s = Sistema::novo(&a, ce, 0., h, &[])?;
    if s.erro > 1e-3 {
        return Err("as juntas não fecham na posição de partida".into());
    }
    out.hiperestatico = hiperestatico(&s);
    let mut v = vec![0.; s.n];
    // velocidade de partida pedida: a mais próxima que as juntas aceitam
    if !ce.inicio.is_empty() {
        let mut ls = vec![];
        for (id, g, x) in &ce.inicio {
            let Some(j) = a.joints.iter().find(|j| j.id == *id) else { continue };
            let Some(l) = s.linha_grau(j, *g) else { continue };
            let x = if *g == Grau::Giro { x.to_radians() } else { *x };
            ls.extend(s.linha(l, x, f64::MIN, f64::MAX, Dono::Atrito(*id)));
        }
        for _ in 0..200 {
            for l in &ls {
                let p = (l.alvo - pd(&l.g, &v)) / l.d;
                v.iter_mut().zip(&l.w).for_each(|(v, w)| *v += w * p);
            }
        }
    }
    let alvo: Vec<f64> = s.rt.iter().map(|x| -x).collect();
    s.fechar(&mut v, &alvo);
    let mut antes = HashMap::new();
    let mut fim: HashMap<Id, (f64, bool)> = HashMap::new();
    // o primeiro quadro mostra o instante zero, com as reações dele
    for k in 0..=quadros * por {
        let t = k as f64 * h;
        if k > 0 {
            s = Sistema::novo(&a, ce, t, h, &[])?;
        }
        let v_antes = v.clone();
        let mut p = passo(&a, ce, &s, &mut v, t, h, &antes, &peles)?;
        // a velocidade mora no meio do passo: na partida só entra meia força
        let parte = if k == 0 { 0.5 } else { 1. };
        v.iter_mut().zip(&v_antes).for_each(|(v, q)| *v = q + (*v - q) * parte);
        let mais = andar(&mut a, &s, &mut v, &p.acerto, t, h);
        p.p_juntas.iter_mut().zip(&mais).for_each(|(p, m)| *p += m / parte);
        if v.iter().any(|x| !x.is_finite()) {
            return Err(format!("a conta divergiu em {t:.3} s; use um passo menor"));
        }
        let meio: Vec<f64> = v.iter().zip(&v_antes).map(|(p, q)| (p + q) / 2.).collect();
        let (mut i, js) = montar(&a, ce, &s, if k == 0 { &v_antes } else { &meio }, &p, t, h);
        for (id, e) in &js {
            if e.batente == 0. {
                fim.remove(id);
                continue;
            }
            // a pancada leva um ou dois passos: a energia é a de todos eles
            let perdeu = (energia(&s, &v_antes) - energia(&s, &v)).max(0.);
            let (total, pico) = fim.entry(*id).or_insert((0., false));
            *total += perdeu;
            if e.batente.abs() > out.fins.get(id).map_or(0., |b| b.forca) {
                *pico = true;
                let pecas = nas_pecas(&a, ce, &s, &p, &i, &v_antes, &v, h, parte);
                out.fins.insert(*id, Batida { t, forca: e.batente.abs(), energia: 0., lugares: s.pl.clone(), pecas });
            }
            if let (true, Some(b)) = (*pico, out.fins.get_mut(id)) {
                if t - b.t < 0.005 {
                    b.energia = *total;
                }
            }
        }
        antes = js;
        out.anotar(ce, &i, h);
        out.batidas.resize(ce.contatos.len(), None);
        for (n, c) in ce.contatos.iter().enumerate() {
            let f = i.contatos.iter().filter(|x| x.a == c.a && x.b == c.b).map(|x| norm(x.forca)).fold(0., f64::max);
            if f > out.batidas[n].as_ref().map_or(0., |b| b.forca) {
                let perdeu = (energia(&s, &v_antes) - energia(&s, &v)).max(0.);
                let resta = 1. - c.restituicao * c.restituicao;
                let pecas = nas_pecas(&a, ce, &s, &p, &i, &v_antes, &v, h, parte);
                out.batidas[n] = Some(Batida { t, forca: f, energia: if resta > 1e-6 { perdeu / resta } else { energia(&s, &v_antes) }, lugares: s.pl.clone(), pecas });
            }
        }
        if k % por == 0 {
            // na partida só meio passo de força entrou: a aceleração é a do passo inteiro
            i.pecas = nas_pecas(&a, ce, &s, &p, &i, &v_antes, &v, h, parte);
            if !i.contatos.is_empty() || antes.values().any(|e| e.batente != 0.) {
                // o passo mudou a velocidade de repente, e não aos poucos como as forças fazem
                let salto: Vec<f64> = v.iter().zip(&v_antes).map(|(d, a)| d - a).collect();
                let e = energia(&s, &salto);
                i.choque = e > 1e-5 && e > 0.1 * energia(&s, &v_antes);
            }
            out.instantes.push(i);
            if !seguir(k as f64 / (quadros * por) as f64) {
                return Err("parado".into());
            }
        }
        endireitar(&mut a);
        let vars = variaveis(&a, t + h);
        let pl: HashMap<Id, Placement> = place(&bodies(&a), &a, &vec![0.; s.n]);
        crate::kin::guardar_giros(&mut a, &pl, &vars);
        guardar_giros_mates(&mut a, &pl, &vars);
    }
    Ok(out)
}

fn hiperestatico(s: &Sistema) -> bool {
    let m = s.j.len();
    let bloco = |i0: usize, i1: usize| {
        let k = i1 - i0;
        let mut a = vec![0.; k * k];
        for i in 0..k {
            for j in 0..k {
                a[i * k + j] = pd(&s.j[i0 + i], &s.mj[i0 + j]);
            }
        }
        posto_l(&a, k).1
    };
    m > 0 && s.per.iter().map(|(_, i, j)| bloco(*i, *j)).sum::<usize>() > s.ps.r
}

/// Graus de giro e curso que, travados, deixam o mecanismo parado, sem travar nenhum duas vezes. Os que têm
/// comando vêm primeiro: na máquina é o motor que segura.
pub fn travas(a: &Assembly, ce: &Cenario) -> Result<Vec<(Id, Grau)>, String> {
    let mut graus: Vec<(bool, Id, Grau)> = a
        .joints
        .iter()
        .filter(|j| !j.suppressed)
        .flat_map(|j| j.kind.graus().iter().filter(|g| matches!(g, Grau::Giro | Grau::Curso)).map(|g| (j.drive_angle.is_none() && j.drive_len.is_none(), j.id, *g)))
        .collect();
    graus.sort_by_key(|x| x.0);
    let mut presas = vec![];
    let mut s = Sistema::novo(a, ce, 0., ce.passo, &presas)?;
    for (_, id, g) in graus {
        let livre = a.joints.iter().find(|j| j.id == id).and_then(|j| s.linha_grau(j, g)).and_then(|l| s.linha(l, 0., 0., 0., Dono::Atrito(id))).is_some();
        if livre {
            presas.push((id, g));
            s = Sistema::novo(a, ce, 0., ce.passo, &presas)?;
        }
    }
    Ok(presas)
}

/// Para cada junta de `ids`, se a força dela sai só do equilíbrio. Quando outro caminho leva a mesma carga, a
/// divisão depende da rigidez das peças, e a reação calculada é só uma das possíveis.
pub fn reacao_unica(a: &Assembly, ce: &Cenario, segurar: &[(Id, Grau)], ids: &[Id]) -> Result<Vec<bool>, String> {
    let s = Sistema::novo(a, ce, 0., ce.passo, segurar)?;
    let posto = |l: &[usize]| {
        let k = l.len();
        let mut m = vec![0.; k * k];
        for (i, x) in l.iter().enumerate() {
            for (j, y) in l.iter().enumerate() {
                m[i * k + j] = pd(&s.j[*x], &s.mj[*y]);
            }
        }
        posto_l(&m, k).1
    };
    Ok(ids
        .iter()
        .map(|id| {
            let (dela, resto): (Vec<usize>, Vec<usize>) = (0..s.j.len()).partition(|i| s.per.iter().any(|(x, de, ate)| x == id && (*de..*ate).contains(i)));
            posto(&dela) + posto(&resto) == s.ps.r
        })
        .collect())
}

/// Equilíbrio parado na posição de agora, com os graus de `segurar` travados. O torque ou a força para
/// segurar sai em `comando`. Erro quando sobra movimento: o mecanismo cairia.
pub fn equilibrio(a: &Assembly, ce: &Cenario, segurar: &[(Id, Grau)]) -> Result<Instante, String> {
    let peles = preparar(a, ce)?;
    let h = ce.passo;
    // parado: comando com `t` vale pelo instante zero
    let mut s = Sistema::novo(a, ce, 0., h, segurar)?;
    s.rt.iter_mut().for_each(|x| *x = 0.);
    if s.erro > 1e-3 {
        return Err("as juntas não fecham nesta posição".into());
    }
    let mut v = vec![0.; s.n];
    let p = passo(a, ce, &s, &mut v, 0., h, &HashMap::new(), &peles)?;
    let sobra = (0..s.corpos.len()).map(|k| norm([v[6 * k], v[6 * k + 1], v[6 * k + 2]]) + norm([v[6 * k + 3], v[6 * k + 4], v[6 * k + 5]]) * 10.).fold(0., f64::max) / h;
    if sobra > 1. {
        return Err("o mecanismo não fica parado: trave ou comande o grau que sobra".into());
    }
    let mut i = montar(a, ce, &s, &v, &p, 0., h).0;
    let zero = vec![0.; s.n];
    i.pecas = nas_pecas(a, ce, &s, &p, &i, &zero, &zero, h, 1.);
    Ok(i)
}

#[cfg(test)]
#[path = "dinamica_tests.rs"]
mod tests;
