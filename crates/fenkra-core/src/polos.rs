// SPDX-License-Identifier: LGPL-2.1-or-later
//! B154: curva e superfície de forma livre editadas por polos (NURBS), sem kernel (ADR 0146).
//!
//! O documento guarda os polos como pontos de referência e, à parte, o grau, os pesos e os nós. Lista
//! de nós vazia quer dizer nós uniformes presos nas pontas: a curva começa no primeiro polo e termina
//! no último. Os nós só ficam gravados depois de "Inserir polo", que põe um nó sem mudar a forma
//! (algoritmo de Boehm) e por isso cria vãos desiguais.
//!
//! O ponto da curva é a média dos polos com peso N·w: subir o peso de um polo puxa a curva para ele, e
//! com todos os pesos iguais a curva é a B-spline comum.

use serde::{Deserialize, Serialize};

pub type V3 = [f64; 3];
type V4 = [f64; 4];

pub const GRAU_MAX: usize = 9;
pub const PESO_MIN: f64 = 0.001;
pub const PESO_MAX: f64 = 1000.;

/// Grau, pesos e nós de uma curva por polos.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ControleCurva {
    pub grau: usize,
    /// peso de cada polo; faltando, vale 1
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pesos: Vec<f64>,
    /// nós com repetição (polos + grau + 1); vazio = uniformes presos nas pontas
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nos: Vec<f64>,
}

impl Default for ControleCurva {
    fn default() -> Self {
        ControleCurva { grau: 3, pesos: vec![], nos: vec![] }
    }
}

/// Grade de polos de uma superfície: os polos vão com o índice de u por fora (`i * n[1] + j`).
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct GradePolos {
    pub n: [usize; 2],
    pub grau: [usize; 2],
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pesos: Vec<f64>,
    /// nós de u e de v; vazio = uniformes presos nas bordas
    #[serde(default)]
    pub nos: [Vec<f64>; 2],
}

/// Nós uniformes presos nas pontas, com vãos de tamanho 1.
pub fn nos_presos(n: usize, grau: usize) -> Vec<f64> {
    let vaos = n.saturating_sub(grau);
    (0..n + grau + 1).map(|i| (i as f64 - grau as f64).clamp(0., vaos as f64)).collect()
}

fn conferir_grau(n: usize, grau: usize) -> Result<(), String> {
    if !(1..=GRAU_MAX).contains(&grau) {
        return Err(format!("o grau precisa ficar entre 1 e {GRAU_MAX}"));
    }
    if n < grau + 1 {
        return Err(format!("grau {grau} precisa de pelo menos {} polos nessa direção: acrescente polos ou baixe o grau", grau + 1));
    }
    Ok(())
}

/// Nós em vigor: os gravados, quando combinam com os polos, ou os uniformes.
fn nos_em_vigor(gravados: &[f64], n: usize, grau: usize) -> Vec<f64> {
    let combina = gravados.len() == n + grau + 1 && gravados.iter().all(|x| x.is_finite()) && gravados.windows(2).all(|w| w[1] >= w[0]) && gravados[n] > gravados[grau];
    if combina {
        gravados.to_vec()
    } else {
        nos_presos(n, grau)
    }
}

fn pesos_em_vigor(gravados: &[f64], n: usize) -> Result<Vec<f64>, String> {
    let v: Vec<f64> = (0..n).map(|i| gravados.get(i).copied().unwrap_or(1.)).collect();
    if v.iter().any(|w| !w.is_finite() || *w <= 0.) {
        return Err("o peso do polo precisa ser maior que zero".into());
    }
    Ok(v)
}

fn com_peso(p: V3, w: f64) -> V4 {
    [p[0] * w, p[1] * w, p[2] * w, w]
}

fn sem_peso(q: V4) -> V3 {
    [q[0] / q[3], q[1] / q[3], q[2] / q[3]]
}

fn entre(a: V4, b: V4, t: f64) -> V4 {
    std::array::from_fn(|k| a[k] * (1. - t) + b[k] * t)
}

/// Vão que contém `t`: o maior k com nós\[k\] <= t, dentro do domínio.
fn vao(nos: &[f64], n: usize, grau: usize, t: f64) -> usize {
    let mut k = grau;
    while k + 1 < n && t >= nos[k + 1] {
        k += 1;
    }
    // vão de tamanho zero no fim do domínio: volta para o último que tem tamanho
    while k > grau && nos[k + 1] <= nos[k] {
        k -= 1;
    }
    k
}

fn de_boor(p: &[V4], nos: &[f64], grau: usize, t: f64) -> V4 {
    let k = vao(nos, p.len(), grau, t);
    let mut q: Vec<V4> = p[k - grau..=k].to_vec();
    for r in 1..=grau {
        for j in (r..=grau).rev() {
            let (a, b) = (nos[j + k - grau], nos[j + 1 + k - r]);
            q[j] = entre(q[j - 1], q[j], if b > a { (t - a) / (b - a) } else { 0. });
        }
    }
    q[grau]
}

/// Insere o nó `t` uma vez: um polo a mais e a mesma curva (Boehm).
fn inserir(p: &[V4], nos: &[f64], grau: usize, t: f64) -> (Vec<V4>, Vec<f64>) {
    let k = vao(nos, p.len(), grau, t);
    let q = (0..=p.len())
        .map(|i| {
            if i + grau <= k {
                p[i]
            } else if i > k {
                p[i - 1]
            } else {
                let (a, b) = (nos[i], nos[i + grau]);
                entre(p[i - 1], p[i], (t - a) / (b - a))
            }
        })
        .collect();
    let mut novos = nos.to_vec();
    novos.insert(k + 1, t);
    (q, novos)
}

/// Meio do vão mais largo: onde o próximo polo ajuda mais.
fn meio_do_maior_vao(nos: &[f64], n: usize, grau: usize) -> f64 {
    let mut melhor = (0., 0.5 * (nos[grau] + nos[n]));
    for w in nos[grau..=n].windows(2) {
        let l = w[1] - w[0];
        if l > melhor.0 + 1e-12 {
            melhor = (l, 0.5 * (w[0] + w[1]));
        }
    }
    melhor.1
}

/// Curva pronta para avaliar e para ir ao kernel.
#[derive(Clone, Debug, PartialEq)]
pub struct CurvaNurbs {
    pub grau: usize,
    pub polos: Vec<V3>,
    pub pesos: Vec<f64>,
    pub nos: Vec<f64>,
}

impl CurvaNurbs {
    pub fn nova(polos: &[V3], c: &ControleCurva, fechada: bool) -> Result<Self, String> {
        let n = polos.len();
        conferir_grau(n, c.grau)?;
        let mut pesos = pesos_em_vigor(&c.pesos, n)?;
        let mut polos = polos.to_vec();
        let nos = if fechada {
            // os primeiros polos voltam no fim e os nós correm soltos: a emenda é lisa como o resto
            polos.extend_from_within(..c.grau);
            pesos.extend_from_within(..c.grau);
            (0..n + 2 * c.grau + 1).map(|i| i as f64).collect()
        } else {
            nos_em_vigor(&c.nos, n, c.grau)
        };
        Ok(CurvaNurbs { grau: c.grau, polos, pesos, nos })
    }

    pub fn dominio(&self) -> (f64, f64) {
        (self.nos[self.grau], self.nos[self.polos.len()])
    }

    pub fn ponto(&self, t: f64) -> V3 {
        let p: Vec<V4> = self.polos.iter().zip(&self.pesos).map(|(p, w)| com_peso(*p, *w)).collect();
        sem_peso(de_boor(&p, &self.nos, self.grau, t))
    }

    /// Pontos para desenhar: `por_vao` em cada vão, com as pontas exatas.
    pub fn amostras(&self, por_vao: usize) -> Vec<V3> {
        let mut v = vec![];
        for w in self.nos[self.grau..=self.polos.len()].windows(2).filter(|w| w[1] > w[0]) {
            v.extend((0..por_vao).map(|k| self.ponto(w[0] + (w[1] - w[0]) * k as f64 / por_vao as f64)));
        }
        v.push(self.ponto(self.dominio().1));
        v
    }
}

/// Acrescenta um polo sem mudar a curva aberta. Devolve os polos e o controle novos.
pub fn inserir_na_curva(polos: &[V3], c: &ControleCurva) -> Result<(Vec<V3>, ControleCurva), String> {
    let n = CurvaNurbs::nova(polos, c, false)?;
    let p: Vec<V4> = n.polos.iter().zip(&n.pesos).map(|(p, w)| com_peso(*p, *w)).collect();
    let (q, nos) = inserir(&p, &n.nos, c.grau, meio_do_maior_vao(&n.nos, p.len(), c.grau));
    Ok((q.iter().map(|x| sem_peso(*x)).collect(), ControleCurva { grau: c.grau, pesos: pesos_curtos(q.iter().map(|x| x[3]).collect()), nos }))
}

/// Pesos todos iguais a 1 não precisam ir para o arquivo.
fn pesos_curtos(v: Vec<f64>) -> Vec<f64> {
    if v.iter().all(|w| (w - 1.).abs() < 1e-12) {
        vec![]
    } else {
        v
    }
}

/// Superfície pronta para avaliar e para ir ao kernel.
#[derive(Clone, Debug, PartialEq)]
pub struct SuperficieNurbs {
    pub n: [usize; 2],
    pub grau: [usize; 2],
    pub polos: Vec<V3>,
    pub pesos: Vec<f64>,
    pub nos: [Vec<f64>; 2],
}

impl SuperficieNurbs {
    pub fn nova(polos: &[V3], g: &GradePolos) -> Result<Self, String> {
        if g.n[0].checked_mul(g.n[1]) != Some(polos.len()) {
            return Err("a grade de polos está incompleta".into());
        }
        conferir_grau(g.n[0], g.grau[0])?;
        conferir_grau(g.n[1], g.grau[1])?;
        Ok(SuperficieNurbs {
            n: g.n,
            grau: g.grau,
            polos: polos.to_vec(),
            pesos: pesos_em_vigor(&g.pesos, polos.len())?,
            nos: [nos_em_vigor(&g.nos[0], g.n[0], g.grau[0]), nos_em_vigor(&g.nos[1], g.n[1], g.grau[1])],
        })
    }

    pub fn dominio(&self, dir: usize) -> (f64, f64) {
        (self.nos[dir][self.grau[dir]], self.nos[dir][self.n[dir]])
    }

    pub fn racional(&self) -> bool {
        self.pesos.iter().any(|w| (w - self.pesos[0]).abs() > 1e-14)
    }

    fn homogeneos(&self) -> Vec<V4> {
        self.polos.iter().zip(&self.pesos).map(|(p, w)| com_peso(*p, *w)).collect()
    }

    pub fn ponto(&self, u: f64, v: f64) -> V3 {
        let linhas: Vec<V4> = self.homogeneos().chunks_exact(self.n[1]).map(|l| de_boor(l, &self.nos[1], self.grau[1], v)).collect();
        sem_peso(de_boor(&linhas, &self.nos[0], self.grau[0], u))
    }
}

/// Acrescenta uma fileira inteira de polos na direção `dir` (0 = u, 1 = v) sem mudar a superfície.
pub fn inserir_na_superficie(polos: &[V3], g: &GradePolos, dir: usize) -> Result<(Vec<V3>, GradePolos), String> {
    let s = SuperficieNurbs::nova(polos, g)?;
    let p = s.homogeneos();
    let [nu, nv] = s.n;
    let (grau, nos) = (s.grau[dir], &s.nos[dir]);
    let t = meio_do_maior_vao(nos, s.n[dir], grau);
    let mut novos_nos = vec![];
    let q: Vec<V4> = if dir == 1 {
        p.chunks_exact(nv)
            .flat_map(|l| {
                let (q, k) = inserir(l, nos, grau, t);
                novos_nos = k;
                q
            })
            .collect()
    } else {
        let colunas: Vec<Vec<V4>> = (0..nv)
            .map(|j| {
                let c: Vec<V4> = (0..nu).map(|i| p[i * nv + j]).collect();
                let (q, k) = inserir(&c, nos, grau, t);
                novos_nos = k;
                q
            })
            .collect();
        (0..=nu).flat_map(|i| colunas.iter().map(move |c| c[i])).collect()
    };
    let mut novo = GradePolos { n: s.n, grau: s.grau, pesos: pesos_curtos(q.iter().map(|x| x[3]).collect()), nos: s.nos.clone() };
    novo.n[dir] += 1;
    novo.nos[dir] = novos_nos;
    Ok((q.iter().map(|x| sem_peso(*x)).collect(), novo))
}

/// Peso do polo `i`, com 1 no que falta.
pub fn peso(pesos: &[f64], i: usize) -> f64 {
    pesos.get(i).copied().unwrap_or(1.)
}

/// Grava o peso do polo `i` numa lista de `n` polos.
pub fn definir_peso(pesos: &mut Vec<f64>, n: usize, i: usize, w: f64) {
    if i >= n {
        return;
    }
    pesos.resize(n, 1.);
    pesos[i] = w;
    *pesos = pesos_curtos(std::mem::take(pesos));
}

/// Polos da mesma fileira de `i` numa grade: `dir` 0 anda em u (v fixo), 1 anda em v (u fixo).
pub fn fileira(n: [usize; 2], i: usize, dir: usize) -> Vec<usize> {
    let (a, b) = (i / n[1].max(1), i % n[1].max(1));
    if dir == 0 {
        (0..n[0]).map(|k| k * n[1] + b).collect()
    } else {
        (0..n[1]).map(|k| a * n[1] + k).collect()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn perto(a: V3, b: V3) {
        assert!((0..3).all(|k| (a[k] - b[k]).abs() < 1e-9), "{a:?} contra {b:?}");
    }

    #[test]
    fn parabola_pelo_polo_do_meio_e_pelo_peso() {
        // grau 2, polos (0,0), (10,20), (20,0): no meio o ponto é (P0 + 2·P1 + P2)/4 = (10, 10)
        let p = [[0., 0., 0.], [10., 20., 0.], [20., 0., 0.]];
        let mut c = ControleCurva { grau: 2, ..Default::default() };
        perto(CurvaNurbs::nova(&p, &c, false).unwrap().ponto(0.5), [10., 10., 0.]);
        // peso 3 no meio: (P0 + 2·3·P1 + P2)/(1 + 6 + 1) = (80/8, 120/8) = (10, 15)
        definir_peso(&mut c.pesos, 3, 1, 3.);
        perto(CurvaNurbs::nova(&p, &c, false).unwrap().ponto(0.5), [10., 15., 0.]);
        // arrastar o polo 20 mm para cima com peso 1 sobe o meio 10 mm
        definir_peso(&mut c.pesos, 3, 1, 1.);
        assert!(c.pesos.is_empty());
        perto(CurvaNurbs::nova(&[p[0], [10., 40., 0.], p[2]], &c, false).unwrap().ponto(0.5), [10., 20., 0.]);
    }

    #[test]
    fn peso_certo_faz_um_quarto_de_circulo_exato() {
        // arco de 90° e raio 10: grau 2 com peso cos(45°) no polo da quina
        let c = ControleCurva { grau: 2, pesos: vec![1., std::f64::consts::FRAC_1_SQRT_2, 1.], nos: vec![] };
        let n = CurvaNurbs::nova(&[[10., 0., 0.], [10., 10., 0.], [0., 10., 0.]], &c, false).unwrap();
        for k in 0..=20 {
            let p = n.ponto(k as f64 / 20.);
            assert!((p[0].hypot(p[1]) - 10.).abs() < 1e-12);
        }
    }

    #[test]
    fn cubica_com_dois_vaos_bate_com_a_conta_a_mao() {
        // 5 polos, grau 3, nós 0,0,0,0,1,2,2,2,2. Em t = 1 os pontos de Bézier dão (P1 + 2·P2 + P3)/4
        let p = [[0., 0., 0.], [10., 8., 0.], [20., 4., 0.], [30., 0., 0.], [40., 0., 0.]];
        let n = CurvaNurbs::nova(&p, &ControleCurva::default(), false).unwrap();
        assert_eq!(n.nos, [0., 0., 0., 0., 1., 2., 2., 2., 2.]);
        perto(n.ponto(1.), [20., 4., 0.]);
        perto(n.ponto(0.), p[0]);
        perto(n.ponto(2.), p[4]);
    }

    #[test]
    fn inserir_polo_nao_muda_a_curva() {
        let p = [[0., 0., 0.], [10., 20., 5.], [20., -5., 0.], [35., 10., 2.], [50., 0., 0.]];
        let c = ControleCurva { grau: 3, pesos: vec![1., 2., 0.5, 1., 1.], nos: vec![] };
        let antes = CurvaNurbs::nova(&p, &c, false).unwrap();
        let (mut q, mut d) = inserir_na_curva(&p, &c).unwrap();
        assert_eq!((q.len(), d.nos.len()), (6, 10));
        for _ in 0..3 {
            (q, d) = inserir_na_curva(&q, &d).unwrap();
        }
        let depois = CurvaNurbs::nova(&q, &d, false).unwrap();
        for k in 0..=40 {
            let t = 2. * k as f64 / 40.;
            perto(antes.ponto(t), depois.ponto(t));
        }
    }

    #[test]
    fn curva_fechada_volta_ao_comeco_sem_quina() {
        let p = [[10., 0., 0.], [0., 10., 0.], [-10., 0., 0.], [0., -10., 0.]];
        let n = CurvaNurbs::nova(&p, &ControleCurva::default(), true).unwrap();
        let (a, b) = n.dominio();
        perto(n.ponto(a), n.ponto(b));
        // B-spline uniforme no nó: (P0 + 4·P1 + P2)/6 = (0, 40/6)
        perto(n.ponto(a), [0., 40. / 6., 0.]);
        let e = 1e-6;
        let (x, y, z) = (n.ponto(b - e), n.ponto(a), n.ponto(a + e));
        assert!((0..3).all(|k| ((y[k] - x[k]) - (z[k] - y[k])).abs() < 1e-10));
    }

    fn grade() -> (Vec<V3>, GradePolos) {
        let polos = (0..3).flat_map(|i| (0..3).map(move |j| [i as f64 * 10., j as f64 * 10., 0.])).collect();
        (polos, GradePolos { n: [3, 3], grau: [2, 2], pesos: vec![], nos: Default::default() })
    }

    #[test]
    fn superficie_sobe_pela_fracao_do_polo_e_pelo_peso() {
        // biquadrática: no centro o polo do meio vale (1/2)·(1/2) = 1/4; subir 40 mm sobe 10 mm
        let (mut p, mut g) = grade();
        p[4][2] = 40.;
        perto(SuperficieNurbs::nova(&p, &g).unwrap().ponto(0.5, 0.5), [10., 10., 10.]);
        // peso 3: z = 40·(3/4) / (3/4 + 3/4) = 20
        definir_peso(&mut g.pesos, 9, 4, 3.);
        let s = SuperficieNurbs::nova(&p, &g).unwrap();
        assert!(s.racional());
        perto(s.ponto(0.5, 0.5), [10., 10., 20.]);
        perto(s.ponto(0., 0.), p[0]);
        perto(s.ponto(1., 1.), p[8]);
    }

    #[test]
    fn inserir_fileira_nao_muda_a_superficie() {
        let (mut p, mut g) = grade();
        p[4][2] = 40.;
        p[1][2] = -7.;
        definir_peso(&mut g.pesos, 9, 5, 2.);
        let antes = SuperficieNurbs::nova(&p, &g).unwrap();
        let (q, h) = inserir_na_superficie(&p, &g, 0).unwrap();
        assert_eq!((h.n, q.len()), ([4, 3], 12));
        let (q, h) = inserir_na_superficie(&q, &h, 1).unwrap();
        assert_eq!((h.n, q.len()), ([4, 4], 16));
        let depois = SuperficieNurbs::nova(&q, &h).unwrap();
        for i in 0..=8 {
            for j in 0..=8 {
                let (u, v) = (i as f64 / 8., j as f64 / 8.);
                perto(antes.ponto(u, v), depois.ponto(u, v));
            }
        }
    }

    #[test]
    fn entrada_errada_diz_o_que_corrigir() {
        let p = [[0.; 3], [1., 0., 0.], [2., 0., 0.]];
        let e = CurvaNurbs::nova(&p, &ControleCurva::default(), false).unwrap_err();
        assert!(e.contains("4 polos"), "{e}");
        assert!(CurvaNurbs::nova(&p, &ControleCurva { grau: 0, ..Default::default() }, false).is_err());
        assert!(CurvaNurbs::nova(&p, &ControleCurva { grau: 2, pesos: vec![1., 0., 1.], nos: vec![] }, false).unwrap_err().contains("peso"));
        let (p, g) = grade();
        assert!(SuperficieNurbs::nova(&p[..8], &g).is_err());
    }

    #[test]
    fn fileiras_da_grade() {
        // grade 3 × 4: o polo 6 é (1, 2)
        assert_eq!(fileira([3, 4], 6, 0), [2, 6, 10]);
        assert_eq!(fileira([3, 4], 6, 1), [4, 5, 6, 7]);
    }
}
