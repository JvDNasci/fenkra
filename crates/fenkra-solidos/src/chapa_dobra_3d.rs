// SPDX-License-Identifier: LGPL-2.1-or-later
//! Sequência de dobra em 3D (B167, ADR 0143): a chapa inteira dobrando passo a passo entre o punção e
//! a matriz, com o avental e a mesa da dobradeira, e o choque de cada aba com eles.
//!
//! A conta de [`crate::chapa_dobra_sim`] (B173) olha a seção perpendicular à dobra e só enxerga as
//! dobras paralelas. Aqui a planificada é cortada nas linhas de dobra e cada painel gira em volta da
//! sua linha, então a aba lateral de uma bandeja também entra na conferência.
//!
//! Quadro da máquina: X atravessa a dobra, Y corre por ela (a origem é o meio da linha) e Z sobe, com o
//! plano dos ombros da matriz em Z = −espessura/2.
//!
//! O que a conta simplifica, e a tela repete:
//! - painel sem raio: gira em volta da linha do meio da zona dobrada;
//! - painel sem espessura: quem ganha meia espessura de cada lado é a ferramenta;
//! - furos e recortes internos contam como material;
//! - conferência por amostragem, a cada [`PASSO_GRAU`] de abertura;
//! - painel contra painel não é conferido.

use crate::chapa_dobra_sim::{Ferramental, Matriz, Puncao, Simulacao};
use crate::geo3d::{add, cross, mul, rotate, sub, V3};
use crate::nesting::{encadeia, P};
use crate::planificada::Planificada;
use fenkra_core::ferramental::Dobradeira;
use fenkra_core::trabalho::Controle;
use fenkra_malha::{Bvh, Malha};
use std::collections::VecDeque;

/// Abertura entre duas posições conferidas (graus).
pub const PASSO_GRAU: f64 = 1.;

/// Uma linha de dobra que liga dois painéis, na chapa plana.
#[derive(Clone, Debug, PartialEq)]
pub struct Ligacao {
    /// meio da linha, dentro da chapa
    pub meio: P,
    /// direção da linha (unitária)
    pub u: P,
    pub comprimento: f64,
    pub cima: bool,
    pub angulo: f64,
    pub ordem: usize,
    /// painéis do lado da normal `(-u.y, u.x)` e do lado oposto
    pub lados: [usize; 2],
}

/// A chapa cortada nas dobras. `dobras` segue os índices de `Planificada::dobras`.
#[derive(Clone, Debug, PartialEq)]
pub struct Modelo {
    pub espessura: f64,
    pub paineis: Vec<Vec<P>>,
    pub dobras: Vec<Ligacao>,
    /// a planificada tem furos, que a conta trata como material
    pub furos: bool,
}

/// O que está na máquina num passo.
#[derive(Clone, Debug, PartialEq)]
pub struct PassoMaquina {
    pub dobra: usize,
    /// ângulo com sobredobra (graus)
    pub angulo: f64,
    pub puncao: Puncao,
    pub matriz: Matriz,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corpo {
    Puncao,
    Matriz,
    Avental,
    Mesa,
}

impl Corpo {
    pub const TODOS: [Corpo; 4] = [Corpo::Puncao, Corpo::Matriz, Corpo::Avental, Corpo::Mesa];

    pub fn nome(self) -> &'static str {
        match self {
            Corpo::Puncao => "punção",
            Corpo::Matriz => "matriz",
            Corpo::Avental => "avental da máquina",
            Corpo::Mesa => "mesa da máquina",
        }
    }
}

/// Primeiro ângulo em que um painel bate num corpo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choque {
    pub painel: usize,
    pub corpo: Corpo,
    pub angulo: f64,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct ResultadoPasso {
    pub choques: Vec<Choque>,
    /// por que o passo ficou sem conferência
    pub nao_conferido: Option<String>,
}

/// Uma posição: cada painel e cada corpo da máquina, em coordenadas da máquina.
#[derive(Clone, Debug, Default)]
pub struct Quadro {
    pub paineis: Vec<Malha>,
    pub maquina: Vec<(Corpo, Malha)>,
}

fn area2(p: &[P]) -> f64 {
    (0..p.len()).map(|i| p[i][0] * p[(i + 1) % p.len()][1] - p[(i + 1) % p.len()][0] * p[i][1]).sum()
}

/// Triangulação por corte de orelhas de um polígono simples (côncavo serve).
pub fn triangular(poly: &[P]) -> Vec<[usize; 3]> {
    let n = poly.len();
    if n < 3 {
        return vec![];
    }
    let mut idx: Vec<usize> = (0..n).collect();
    if area2(poly) < 0. {
        idx.reverse();
    }
    let cross = |a: P, b: P, c: P| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let dentro = |p: P, a: P, b: P, c: P| cross(a, b, p) >= -1e-12 && cross(b, c, p) >= -1e-12 && cross(c, a, p) >= -1e-12;
    let mut out = vec![];
    let mut guarda = 0;
    while idx.len() > 3 && guarda < n * n {
        guarda += 1;
        let m = idx.len();
        let mut cortou = false;
        for i in 0..m {
            let (ia, ib, ic) = (idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]);
            let (a, b, c) = (poly[ia], poly[ib], poly[ic]);
            if cross(a, b, c) <= 1e-12 {
                continue;
            }
            if idx.iter().any(|&k| k != ia && k != ib && k != ic && dentro(poly[k], a, b, c)) {
                continue;
            }
            out.push([ia, ib, ic]);
            idx.remove(i);
            cortou = true;
            break;
        }
        if !cortou {
            break;
        }
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    out
}

/// Tira pontos repetidos e os que estão no meio de uma reta.
fn limpo(p: &[P]) -> Vec<P> {
    let mut v: Vec<P> = p.to_vec();
    loop {
        let n = v.len();
        if n < 3 {
            return v;
        }
        let sobra = (0..n).find(|&i| {
            let (a, b, c) = (v[(i + n - 1) % n], v[i], v[(i + 1) % n]);
            let (l, m) = ((b[0] - a[0]).hypot(b[1] - a[1]), (c[0] - b[0]).hypot(c[1] - b[1]));
            l < 1e-6 || m < 1e-6 || ((b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])).abs() <= 1e-9 * l * m
        });
        match sobra {
            Some(i) => drop(v.remove(i)),
            None => return v,
        }
    }
}

fn dentro(poly: &[P], p: P) -> bool {
    let n = poly.len();
    let mut d = false;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            d = !d;
        }
    }
    d
}

/// Trecho da reta `m + s·u` dentro do polígono que contém `s = 0`: `[(s, aresta); 2]`. Vértice em cima
/// da reta conta do lado `zero_positivo`: num canto recortado, só um dos dois lados dá a aba.
fn corda(poly: &[P], m: P, u: P, zero_positivo: bool) -> Option<[(f64, usize); 2]> {
    let lado = |p: P| u[0] * (p[1] - m[1]) - u[1] * (p[0] - m[0]);
    let positivo = |p: P| if zero_positivo { lado(p) > -1e-6 } else { lado(p) > 1e-6 };
    let n = poly.len();
    let mut c: Vec<(f64, usize)> = vec![];
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if positivo(a) != positivo(b) {
            let (la, lb) = (lado(a), lado(b));
            let t = (la / (la - lb)).clamp(0., 1.);
            let q = [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
            c.push(((q[0] - m[0]) * u[0] + (q[1] - m[1]) * u[1], i));
        }
    }
    c.sort_by(|x, y| x.0.total_cmp(&y.0));
    c.chunks_exact(2).find(|w| w[0].0 < 0. && w[1].0 > 0.).map(|w| [w[0], w[1]])
}

/// Corta o polígono pela corda.
fn cortar(poly: &[P], m: P, u: P, c: [(f64, usize); 2]) -> [Vec<P>; 2] {
    let n = poly.len();
    let ponto = |s: f64| [m[0] + s * u[0], m[1] + s * u[1]];
    let metade = |de: (f64, usize), ate: (f64, usize)| {
        let mut v = vec![ponto(de.0)];
        let mut i = (de.1 + 1) % n;
        loop {
            v.push(poly[i]);
            if i == ate.1 {
                break;
            }
            i = (i + 1) % n;
        }
        v.push(ponto(ate.0));
        limpo(&v)
    };
    [metade(c[0], c[1]), metade(c[1], c[0])]
}

/// Corta a planificada nas linhas de dobra. O erro diz qual dobra não deu.
pub fn montar(plana: &Planificada) -> Result<Modelo, String> {
    let mut lacos = encadeia(&plana.contorno);
    if lacos.len() != 1 {
        return Err(format!("a vista 3D precisa de um contorno externo só, e a planificada tem {}", lacos.len()));
    }
    let esp = plana.espessura;
    let mut paineis = vec![limpo(&lacos.remove(0))];
    let mut cordas = vec![];
    for d in &plana.dobras {
        if d.curva.len() > 2 {
            return Err(format!("a dobra {} é curva: a vista 3D só gira a chapa em volta de uma reta", d.ordem));
        }
        let m = [(d.a[0] + d.b[0]) / 2., (d.a[1] + d.b[1]) / 2.];
        let l = (d.b[0] - d.a[0]).hypot(d.b[1] - d.a[1]);
        if l < 1e-6 {
            return Err(format!("a dobra {} não tem comprimento", d.ordem));
        }
        let u = [(d.b[0] - d.a[0]) / l, (d.b[1] - d.a[1]) / l];
        let folga = 2. * esp + d.desenvolvido + 1.;
        let erro = |c: &[(f64, usize); 2]| (c[0].0 + l / 2.).abs().max((c[1].0 - l / 2.).abs());
        let melhor = paineis
            .iter()
            .enumerate()
            .flat_map(|(i, p)| [false, true].into_iter().filter_map(move |z| corda(p, m, u, z).map(|c| (i, c))))
            .min_by(|x, y| erro(&x.1).total_cmp(&erro(&y.1)));
        let Some((i, c)) = melhor.filter(|x| erro(&x.1) <= folga) else {
            return Err(format!("a linha da dobra {} não atravessa a chapa de borda a borda: a vista 3D não sabe separar a aba", d.ordem));
        };
        let [a, b] = cortar(&paineis[i], m, u, c);
        if a.len() < 3 || b.len() < 3 {
            return Err(format!("a dobra {} está na borda da chapa e não separa aba nenhuma", d.ordem));
        }
        paineis[i] = a;
        paineis.push(b);
        let s = (c[0].0 + c[1].0) / 2.;
        cordas.push(([m[0] + s * u[0], m[1] + s * u[1]], u, c[1].0 - c[0].0));
    }
    let mut dobras = vec![];
    for (d, (meio, u, comprimento)) in plana.dobras.iter().zip(cordas) {
        let de = |k: f64| paineis.iter().position(|p| dentro(p, [meio[0] - k * u[1], meio[1] + k * u[0]]));
        let (Some(a), Some(b)) = (de(1e-3), de(-1e-3)) else {
            return Err(format!("não achei as duas abas da dobra {}", d.ordem));
        };
        if a == b {
            return Err(format!("a dobra {} não separa a chapa em duas partes", d.ordem));
        }
        dobras.push(Ligacao { meio, u, comprimento, cima: d.cima, angulo: d.angulo, ordem: d.ordem, lados: [a, b] });
    }
    Ok(Modelo { espessura: esp, paineis, dobras, furos: !plana.furos.is_empty() })
}

/// Movimento rígido: `rot` por colunas.
#[derive(Clone, Copy)]
struct Rigido {
    rot: [V3; 3],
    o: V3,
}

impl Rigido {
    fn dir(&self, v: V3) -> V3 {
        add(add(mul(self.rot[0], v[0]), mul(self.rot[1], v[1])), mul(self.rot[2], v[2]))
    }
    fn ponto(&self, p: V3) -> V3 {
        add(self.dir(p), self.o)
    }
    /// Giro de `ang` (rad) em volta da reta que passa em `c` com direção `k`.
    fn giro(c: V3, k: V3, ang: f64) -> Rigido {
        let rot = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].map(|e| rotate(e, k, ang));
        let mut r = Rigido { rot, o: [0.; 3] };
        r.o = sub(c, r.dir(c));
        r
    }
    /// Primeiro `b`, depois `self`.
    fn apos(&self, b: &Rigido) -> Rigido {
        Rigido { rot: b.rot.map(|c| self.dir(c)), o: self.ponto(b.o) }
    }
}

impl Modelo {
    /// Quanto a linha da dobra desce no V, com a abertura `ang` (graus).
    fn descida(p: &PassoMaquina, ang: f64) -> f64 {
        p.matriz.abertura_v / 2. * (ang / 2.).to_radians().min(1.5).tan()
    }

    /// Posição de cada painel com as dobras `feitas` prontas e a dobra do passo aberta em `ang` graus.
    fn lugares(&self, feitas: &[bool], p: &PassoMaquina, ang: f64) -> Vec<Rigido> {
        let d = &self.dobras[p.dobra];
        let s = if d.cima { 1. } else { -1. };
        let c = [d.meio[0], d.meio[1], 0.];
        // da chapa para a máquina: X = −n·s, Y = u, Z = z·s
        let base = Rigido { rot: [[d.u[1] * s, d.u[0], 0.], [-d.u[0] * s, d.u[1], 0.], [0., 0., s]], o: [0.; 3] };
        let base = Rigido { o: mul(base.dir(c), -1.), ..base };
        let desce = Rigido { rot: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]], o: [0., 0., -Self::descida(p, ang)] };
        let meia = (ang / 2.).to_radians();
        // lado 0 está em +n, que é X negativo quando a dobra é para cima
        let sobe = |x_positivo: bool| desce.apos(&Rigido::giro([0.; 3], [0., 1., 0.], if x_positivo { -meia } else { meia })).apos(&base);
        let mut out: Vec<Option<Rigido>> = vec![None; self.paineis.len()];
        out[d.lados[0]] = Some(sobe(!d.cima));
        out[d.lados[1]] = Some(sobe(d.cima));
        let mut fila = VecDeque::from(d.lados.to_vec());
        while let Some(i) = fila.pop_front() {
            let Some(pai) = out[i] else { continue };
            for (j, e) in self.dobras.iter().enumerate() {
                let Some(k) = e.lados.iter().position(|x| *x == i) else { continue };
                let outro = e.lados[1 - k];
                if j == p.dobra || out[outro].is_some() {
                    continue;
                }
                let giro = if feitas.get(j).copied().unwrap_or(false) {
                    // do painel pronto para o vizinho, no plano da chapa
                    let n = [-e.u[1], e.u[0], 0.];
                    let m = if k == 0 { mul(n, -1.) } else { n };
                    let eixo = cross(m, [0., 0., 1.]);
                    Rigido::giro([e.meio[0], e.meio[1], 0.], eixo, if e.cima { e.angulo } else { -e.angulo }.to_radians())
                } else {
                    Rigido { rot: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]], o: [0.; 3] }
                };
                out[outro] = Some(pai.apos(&giro));
                fila.push_back(outro);
            }
        }
        // toda dobra liga dois painéis, então nenhum fica solto
        out.into_iter().map(|x| x.unwrap_or(base)).collect()
    }

    /// Superfície média de cada painel.
    fn superficies(&self, feitas: &[bool], p: &PassoMaquina, ang: f64) -> Vec<Malha> {
        let l = self.lugares(feitas, p, ang);
        self.paineis
            .iter()
            .zip(&l)
            .map(|(q, r)| Malha { pos: q.iter().map(|v| r.ponto([v[0], v[1], 0.])).collect(), tris: triangular(q).iter().map(|t| t.map(|i| i as u32)).collect(), ..Default::default() })
            .collect()
    }

    /// Punção, matriz, avental e mesa. `folga` engorda as laterais (a conferência passa meia espessura).
    fn maquina(&self, p: &PassoMaquina, m: &Dobradeira, ang: f64, folga: f64) -> Vec<(Corpo, Malha)> {
        let meia = self.espessura / 2.;
        let ponta = -Self::descida(p, ang) + if folga > 0. { 0. } else { meia };
        let ferramenta = (self.dobras[p.dobra].comprimento - 2. * (self.espessura + 1.)).max(1.);
        let (pu, ma) = (&p.puncao, &p.matriz);
        let corpo = pu.largura_corpo / 2.;
        let tg = (pu.angulo / 2.).to_radians().tan();
        let sobe = (corpo / tg).min(pu.altura);
        let largo = (sobe * tg).min(corpo);
        let mut perfil = vec![[-folga.max(0.05), ponta], [folga.max(0.05), ponta], [largo + folga, ponta + sobe]];
        if sobe < pu.altura - 1e-6 {
            perfil.extend([[largo + folga, ponta + pu.altura], [-largo - folga, ponta + pu.altura]]);
        }
        perfil.push([-largo - folga, ponta + sobe]);
        let (v, topo) = (ma.abertura_v / 2., -meia);
        let fundo = topo - (v / (ma.angulo_v / 2.).to_radians().tan()).min(0.9 * ma.altura);
        let (fora, base) = (v + ma.ombro + folga, topo - ma.altura);
        let direita = vec![[0., fundo], [0., base], [fora, base], [fora, topo], [v, topo]];
        let esquerda: Vec<P> = direita.iter().rev().map(|q| [-q[0], q[1]]).collect();
        let caixa = |x: f64, z0: f64, z1: f64| vec![[-x, z0], [x, z0], [x, z1], [-x, z1]];
        let alto = ponta + pu.altura;
        vec![
            (Corpo::Puncao, prisma(&perfil, ferramenta)),
            (Corpo::Matriz, prisma(&direita, ferramenta)),
            (Corpo::Matriz, prisma(&esquerda, ferramenta)),
            (Corpo::Avental, prisma(&caixa(m.avental_espessura / 2. + folga, alto, alto + m.avental_altura), m.comprimento)),
            (Corpo::Mesa, prisma(&caixa(m.mesa_largura / 2. + folga, base - m.mesa_altura, base), m.comprimento)),
        ]
    }

    /// Posição para desenhar: painéis com a espessura da chapa e a máquina no tamanho certo.
    pub fn quadro(&self, feitas: &[bool], p: &PassoMaquina, m: &Dobradeira, ang: f64) -> Quadro {
        let l = self.lugares(feitas, p, ang);
        let paineis = self.paineis.iter().zip(&l).map(|(q, r)| {
            let mut x = prisma_z(q, self.espessura);
            for v in &mut x.pos {
                *v = r.ponto(*v);
            }
            x
        });
        Quadro { paineis: paineis.collect(), maquina: self.maquina(p, m, ang, 0.) }
    }

    /// Choques de um passo, abrindo de zero ao ângulo com sobredobra. `None` quando cancelado.
    pub fn conferir_passo(&self, feitas: &[bool], p: &PassoMaquina, m: &Dobradeira, ctl: &Controle) -> Option<Vec<Choque>> {
        let n = (p.angulo / PASSO_GRAU).ceil().max(1.) as usize;
        let ativa = &self.dobras[p.dobra];
        let mut out: Vec<Choque> = vec![];
        for k in 0..=n {
            if ctl.cancelado() {
                return None;
            }
            let ang = p.angulo * k as f64 / n as f64;
            let corpos: Vec<(Corpo, Bvh)> = self.maquina(p, m, ang, self.espessura / 2.).iter().map(|(c, x)| (*c, Bvh::nova(x))).collect();
            for (i, s) in self.superficies(feitas, p, ang).iter().enumerate() {
                let b = Bvh::nova(s);
                for (c, x) in &corpos {
                    // as duas abas da dobra em curso encostam no punção e na matriz de propósito
                    let encosta = ativa.lados.contains(&i) && matches!(c, Corpo::Puncao | Corpo::Matriz);
                    if encosta || out.iter().any(|y| y.painel == i && y.corpo == *c) {
                        continue;
                    }
                    if !b.cruzamentos(x).is_empty() || s.pos.iter().any(|q| x.contem(*q)) {
                        out.push(Choque { painel: i, corpo: *c, angulo: ang });
                    }
                }
            }
        }
        Some(out)
    }
}

/// Prisma do polígono `perfil` (X, Z) ao longo de Y, centrado.
fn prisma(perfil: &[P], comprimento: f64) -> Malha {
    let mut m = prisma_z(perfil, comprimento);
    for v in &mut m.pos {
        *v = [v[0], -v[2], v[1]];
    }
    m
}

/// Prisma do polígono (X, Y) ao longo de Z, centrado, com as normais para fora.
pub fn prisma_z(poly: &[P], altura: f64) -> Malha {
    let mut q = poly.to_vec();
    if area2(&q) < 0. {
        q.reverse();
    }
    let n = q.len() as u32;
    let mut m = Malha::default();
    for z in [-altura / 2., altura / 2.] {
        m.pos.extend(q.iter().map(|p| [p[0], p[1], z]));
    }
    for t in triangular(&q) {
        let t = t.map(|i| i as u32);
        m.tris.push([t[2], t[1], t[0]]);
        m.tris.push([t[0] + n, t[1] + n, t[2] + n]);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        m.tris.push([i, j, j + n]);
        m.tris.push([i, j + n, i + n]);
    }
    m
}

/// O que vai à máquina em cada passo da simulação; o erro de um passo diz o que falta nele.
pub fn passos_da(s: &Simulacao, f: &Ferramental) -> Vec<Result<PassoMaquina, String>> {
    s.passos
        .iter()
        .map(|p| {
            let puncao = f.puncoes.iter().find(|x| x.nome == p.puncao).ok_or("sem punção que sirva nesta dobra")?;
            let matriz = f.matrizes.iter().find(|x| x.nome == p.matriz).ok_or("sem matriz que sirva nesta dobra")?;
            let angulo = if p.sobredobra > 0. { p.sobredobra } else { p.alvo };
            if !(angulo > 0. && angulo < 170.) {
                return Err(format!("ângulo de {angulo:.0}°: a dobra em V vai até 170°"));
            }
            Ok(PassoMaquina { dobra: p.dobra, angulo, puncao: puncao.clone(), matriz: matriz.clone() })
        })
        .collect()
}

/// Dobras já prontas antes do passo `n`.
pub fn feitas_antes(s: &Simulacao, n: usize, total: usize) -> Vec<bool> {
    let mut v = vec![false; total];
    for p in s.passos.iter().take(n) {
        if let Some(x) = v.get_mut(p.dobra) {
            *x = true;
        }
    }
    v
}

/// Confere a sequência inteira. `None` quando cancelada.
pub fn conferir(modelo: &Modelo, s: &Simulacao, passos: &[Result<PassoMaquina, String>], m: &Dobradeira, ctl: &Controle) -> Option<Vec<ResultadoPasso>> {
    ctl.definir_total(passos.len() as u32);
    let mut out = vec![];
    for (n, p) in passos.iter().enumerate() {
        out.push(match p {
            Ok(p) => ResultadoPasso { choques: modelo.conferir_passo(&feitas_antes(s, n, modelo.dobras.len()), p, m, ctl)?, nao_conferido: None },
            Err(e) => ResultadoPasso { choques: vec![], nao_conferido: Some(e.clone()) },
        });
        ctl.avancar();
    }
    Some(out)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::planificada::{DobraPlana, Entidade, Propriedades};

    fn plana(contorno: &[P], dobras: &[(P, P)]) -> Planificada {
        let n = contorno.len();
        Planificada {
            espessura: 2.,
            material: String::new(),
            contorno: (0..n).map(|i| Entidade::Linha(contorno[i], contorno[(i + 1) % n])).collect(),
            furos: vec![],
            ferramenta: vec![],
            dobras: dobras.iter().enumerate().map(|(i, (a, b))| DobraPlana { curva: vec![], ordem: i + 1, rotulo: String::new(), a: *a, b: *b, cima: true, angulo: 90., raio: 2., desenvolvido: 3. }).collect(),
            propriedades: Propriedades { largura: 0., altura: 0., area: 0., volume: 0., massa: None, dobras: dobras.len() },
            sobreposicoes: vec![],
            ausentes: vec![],
        }
    }

    /// Canal de 200 x 100 com duas dobras a `perna` das pontas.
    fn canal(perna: f64) -> Planificada {
        plana(&[[0., 0.], [200., 0.], [200., 100.], [0., 100.]], &[([perna, 0.], [perna, 100.]), ([200. - perna, 0.], [200. - perna, 100.])])
    }

    /// Bandeja de fundo 200 x 200 e quatro abas de 50, com os cantos recortados.
    fn bandeja() -> Planificada {
        let c = [[50., 0.], [250., 0.], [250., 50.], [300., 50.], [300., 250.], [250., 250.], [250., 300.], [50., 300.], [50., 250.], [0., 250.], [0., 50.], [50., 50.]];
        plana(&c, &[([50., 50.], [250., 50.]), ([50., 250.], [250., 250.]), ([50., 50.], [50., 250.]), ([250., 50.], [250., 250.])])
    }

    fn maquina() -> Dobradeira {
        Dobradeira { nome: "teste".into(), comprimento: 1000., altura_livre: 0., avental_espessura: 30., avental_altura: 300., mesa_largura: 60., mesa_altura: 300., sugestao: false }
    }

    fn passo(dobra: usize, altura: f64) -> PassoMaquina {
        PassoMaquina {
            dobra,
            angulo: 90.,
            puncao: Puncao { nome: "p".into(), angulo: 85., raio_ponta: 1., altura, largura_corpo: 20. },
            matriz: Matriz { nome: "m".into(), abertura_v: 16., angulo_v: 85., altura: 60., ombro: 10. },
        }
    }

    fn perto(a: V3, b: V3) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6)
    }

    #[test]
    fn corta_a_bandeja_em_fundo_e_quatro_abas() {
        let m = montar(&bandeja()).unwrap();
        let mut a: Vec<f64> = m.paineis.iter().map(|p| area2(p).abs() / 2.).collect();
        a.sort_by(f64::total_cmp);
        assert_eq!(a.iter().map(|x| x.round() as i64).collect::<Vec<_>>(), [10_000, 10_000, 10_000, 10_000, 40_000]);
        assert!(m.dobras.iter().all(|d| (d.comprimento - 200.).abs() < 1e-6));
    }

    #[test]
    fn a_dobra_de_90_poe_as_abas_a_45_graus() {
        let m = montar(&canal(40.)).unwrap();
        // a aba de 40 mm da dobra 1, com a ponta 40·cos 45° acima da linha, que desce V/2
        let s = m.superficies(&[false, false], &passo(0, 100.), 90.);
        let h = 40. * 0.5f64.sqrt();
        let pontas = [[h, h - 8.], [-h, h - 8.]];
        assert!(s.iter().flat_map(|x| &x.pos).any(|q| pontas.iter().any(|w| (q[0] - w[0]).abs() < 1e-6 && (q[2] - w[1]).abs() < 1e-6)), "{s:?}");
        // com a dobra 0 pronta, a perna fica a 90 graus do fundo de 120 mm: (120 − 40)·cos 45°
        let s = m.superficies(&[true, false], &passo(1, 100.), 90.);
        let x = 80. * 0.5f64.sqrt();
        assert!(s.iter().flat_map(|x| &x.pos).any(|q| (q[0].abs() - x).abs() < 1e-6 && (q[2] - (160. * 0.5f64.sqrt() - 8.)).abs() < 1e-6), "{s:?}");
    }

    #[test]
    fn dobra_para_baixo_tambem_sobe_na_maquina() {
        let mut p = canal(40.);
        p.dobras[0].cima = false;
        let m = montar(&p).unwrap();
        let alto = m.superficies(&[false, false], &passo(0, 100.), 90.).iter().flat_map(|x| x.pos.clone()).map(|q| q[2]).fold(f64::MIN, f64::max);
        assert!((alto - (160. * 0.5f64.sqrt() - 8.)).abs() < 1e-6, "{alto}");
    }

    #[test]
    fn canal_aberto_cabe_e_canal_fechado_bate_no_puncao() {
        let ctl = Controle::novo();
        let m = montar(&canal(40.)).unwrap();
        assert_eq!(m.conferir_passo(&[true, false], &passo(1, 100.), &maquina(), &ctl), Some(vec![]));
        // pernas de 90 mm com fundo de 20: a perna pronta atravessa o punção
        let m = montar(&canal(90.)).unwrap();
        let c = m.conferir_passo(&[true, false], &passo(1, 100.), &maquina(), &ctl).unwrap();
        assert!(c.iter().any(|x| x.corpo == Corpo::Puncao && x.angulo > 0.), "{c:?}");
    }

    #[test]
    fn aba_lateral_da_bandeja_bate_no_avental_com_puncao_baixo() {
        let ctl = Controle::novo();
        let m = montar(&bandeja()).unwrap();
        let feitas = [true, true, false, false];
        assert_eq!(m.conferir_passo(&feitas, &passo(2, 100.), &maquina(), &ctl), Some(vec![]), "punção de 100 passa por cima das abas de 50");
        let c = m.conferir_passo(&feitas, &passo(2, 40.), &maquina(), &ctl).unwrap();
        assert!(!c.is_empty() && c.iter().all(|x| x.corpo == Corpo::Avental), "{c:?}");
    }

    #[test]
    fn cancelar_nao_devolve_resultado() {
        let ctl = Controle::novo();
        ctl.cancelar();
        assert_eq!(montar(&canal(40.)).unwrap().conferir_passo(&[false, false], &passo(0, 100.), &maquina(), &ctl), None);
    }

    #[test]
    fn dobra_que_nao_da_para_girar_diz_qual_e() {
        let mut p = canal(40.);
        p.dobras[1].curva = vec![[160., 0.], [161., 50.], [160., 100.]];
        assert!(montar(&p).unwrap_err().contains("dobra 2"));
        let mut p = canal(40.);
        p.dobras[0].b = [40., 50.];
        assert!(montar(&p).unwrap_err().contains("dobra 1"));
    }

    #[test]
    fn prisma_fecha_e_tem_o_volume_da_conta() {
        let m = prisma(&[[0., 0.], [10., 0.], [10., 5.], [0., 5.]], 20.);
        assert!((m.volume() - 1000.).abs() < 1e-6, "{}", m.volume());
        assert!(perto(m.pos[0], [0., 10., 0.]) || perto(m.pos[0], [0., -10., 0.]));
    }
}
