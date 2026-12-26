// SPDX-License-Identifier: LGPL-2.1-or-later
//! Acabamento de superfície em passes paralelos com ponta esférica (B588, ADR 0127).
//!
//! A esfera cai na vertical sobre a malha da peça até encostar em face, aresta ou vértice: a altura em que
//! ela para nunca invade a peça. Os passes são retos vistos de cima e a distância entre eles sai da altura
//! de crista pedida. A mesma queda, com a esfera um fio menor, confere o G-code lido de volta.

use crate::geo::{self, Laco, Regiao, P2, P3};

/// Seno da inclinação lateral a partir do qual a crista deixa de ser garantida (75,5°).
const LATERAL_MAX: f64 = 0.968_246;
/// Teto de pontos de um programa.
pub const TETO_PONTOS: usize = 400_000;

/// Distância entre passes que deixa a crista `h` num plano, com ponta de raio `r`: p = 2·√(2·r·h − h²).
pub fn passo_da_crista(r: f64, h: f64) -> f64 {
    2. * (2. * r * h - h * h).max(0.).sqrt()
}

/// Altura da crista entre dois passes à distância `p` um do outro: h = r − √(r² − p²/4).
pub fn crista(r: f64, p: f64) -> f64 {
    r - (r * r - 0.25 * p * p).max(0.).sqrt()
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Normal unitária do triângulo; `None` se ele não tem área.
pub(crate) fn normal(t: &[P3; 3]) -> Option<P3> {
    let (u, v) = (sub(t[1], t[0]), sub(t[2], t[0]));
    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    (l > 1e-12).then(|| n.map(|x| x / l))
}

/// Triângulos virados para a ferramenta, numa grade vista de cima.
pub struct Queda {
    tris: Vec<([P3; 3], P3)>,
    origem: P2,
    cel: f64,
    n: [usize; 2],
    grade: Vec<Vec<u32>>,
}

impl Queda {
    /// Prepara a queda de esferas de raio até `raio`. `tris` nas coordenadas da máquina, normal para fora.
    pub fn nova(tris: &[[P3; 3]], raio: f64) -> Self {
        // num sólido fechado a esfera que desce só encosta no que está virado para cima, bordas incluídas
        let tris: Vec<([P3; 3], P3)> = tris.iter().filter_map(|t| normal(t).filter(|n| n[2] > 1e-9).map(|n| (*t, n))).collect();
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in tris.iter().flat_map(|t| &t.0) {
            for k in 0..2 {
                (lo[k], hi[k]) = (lo[k].min(p[k] - raio), hi[k].max(p[k] + raio));
            }
        }
        if tris.is_empty() {
            (lo, hi) = ([0.; 2], [0.; 2]);
        }
        let maior = (hi[0] - lo[0]).max(hi[1] - lo[1]);
        let cel = (0.5 * raio).max(maior / 400.).max(1e-3);
        let n = [0, 1].map(|k| ((hi[k] - lo[k]) / cel) as usize + 1);
        let mut q = Queda { tris, origem: lo, cel, n, grade: vec![vec![]; n[0] * n[1]] };
        for i in 0..q.tris.len() {
            let t = q.tris[i].0;
            let faixa = [0, 1].map(|k| {
                let a = t.iter().map(|p| p[k]).fold(f64::MAX, f64::min) - raio;
                let b = t.iter().map(|p| p[k]).fold(f64::MIN, f64::max) + raio;
                (q.casa(k, a), q.casa(k, b))
            });
            for y in faixa[1].0..=faixa[1].1 {
                for x in faixa[0].0..=faixa[0].1 {
                    q.grade[y * n[0] + x].push(i as u32);
                }
            }
        }
        q
    }

    fn casa(&self, k: usize, v: f64) -> usize {
        (((v - self.origem[k]) / self.cel).max(0.) as usize).min(self.n[k] - 1)
    }

    /// Altura do centro da esfera de raio `r` parada em `p`; `None` se não há peça embaixo dela.
    pub fn centro(&self, p: P2, r: f64) -> Option<f64> {
        self.contato(p, r).map(|c| c.0)
    }

    /// Como `centro`, e o ponto de contato visto de cima se ela para no meio de uma face (`None` se é numa
    /// aresta ou num vértice).
    pub fn contato(&self, p: P2, r: f64) -> Option<(f64, Option<P2>)> {
        if (0..2).any(|k| p[k] < self.origem[k] || p[k] > self.origem[k] + self.cel * self.n[k] as f64) {
            return None;
        }
        let mut c = (f64::MIN, None);
        for i in &self.grade[self.casa(1, p[1]) * self.n[0] + self.casa(0, p[0])] {
            let (t, n) = &self.tris[*i as usize];
            if t[0][2].max(t[1][2]).max(t[2][2]) + r >= c.0 {
                let novo = encosta(t, *n, p, r);
                // empate entre a face e a aresta dela conta como face
                if novo.0 > c.0 || (novo.0 == c.0 && novo.1.is_some()) {
                    c = novo;
                }
            }
        }
        (c.0 > f64::MIN).then_some(c)
    }
}

/// Altura do centro da esfera que encosta no triângulo e o ponto de contato, se é no meio dele; `f64::MIN` se
/// passa ao lado.
fn encosta(t: &[P3; 3], n: P3, p: P2, r: f64) -> (f64, Option<P2>) {
    // face: o ponto de contato fica a um raio do centro, contra a normal
    let c = [p[0] - r * n[0], p[1] - r * n[1]];
    let lado = |a: P3, b: P3| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    if lado(t[0], t[1]) >= 0. && lado(t[1], t[2]) >= 0. && lado(t[2], t[0]) >= 0. {
        // dentro da face: arestas e vértices do mesmo plano ficam mais baixos
        return (t[0][2] - (n[0] * (c[0] - t[0][0]) + n[1] * (c[1] - t[0][1])) / n[2] + r * n[2], Some(c));
    }
    let mut z = f64::MIN;
    for k in 0..3 {
        let (a, b) = (t[k], t[(k + 1) % 3]);
        let (wx, wy) = (p[0] - a[0], p[1] - a[1]);
        let d2 = wx * wx + wy * wy;
        if d2 <= r * r {
            z = z.max(a[2] + (r * r - d2).sqrt());
        }
        // aresta: distância do centro à reta igual ao raio, a raiz de cima
        let u = sub(b, a);
        let l2 = u[0] * u[0] + u[1] * u[1] + u[2] * u[2];
        let aa = (u[0] * u[0] + u[1] * u[1]) / l2.max(1e-30);
        if aa < 1e-12 {
            continue;
        }
        let q = wx * u[0] + wy * u[1];
        let bb = -2. * q * u[2] / l2;
        let cc = d2 - q * q / l2 - r * r;
        let disc = bb * bb - 4. * aa * cc;
        if disc < 0. {
            continue;
        }
        let h = (disc.sqrt() - bb) / (2. * aa);
        if (0. ..=1.).contains(&((q + h * u[2]) / l2)) {
            z = z.max(a[2] + h);
        }
    }
    (z, None)
}

/// O que pede uma operação de superfície, nas coordenadas da máquina.
pub struct Pedido<'a> {
    pub queda: &'a Queda,
    /// a superfície a acabar, vista de cima
    pub regiao: &'a Regiao,
    /// a mesma, alargada de um raio: na beira de uma ladeira o centro da esfera fica do lado de fora
    pub larga: &'a Regiao,
    /// triângulos da superfície a acabar, para a inclinação
    pub alvo: &'a [[P3; 3]],
    pub raio: f64,
    pub sobremetal: f64,
    pub crista: f64,
    pub por_y: bool,
    pub tolerancia: f64,
    /// camadas de desbaste acima do acabamento: altura em que o material começa, passe e passo lateral
    pub camadas: Option<(f64, f64, f64)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Passadas {
    /// caminhos da ponta da ferramenta; entre um e outro ela sobe
    pub linhas: Vec<Vec<P3>>,
    /// ponto mais baixo
    pub z_min: f64,
    /// há superfície em pé demais para garantir a crista
    pub em_pe: bool,
}

impl Pedido<'_> {
    fn ponto(&self, u: f64, v: f64) -> P2 {
        if self.por_y { [v, u] } else { [u, v] }
    }
    /// Altura da ponta em `p`, com o sobremetal.
    fn ponta(&self, p: P2) -> Option<f64> {
        self.queda.centro(p, self.raio + self.sobremetal).map(|z| z - self.raio)
    }

    /// Serve para acabar: está sobre a superfície, ou ao lado dela com a esfera ainda encostada na face. O
    /// contato é medido na malha da peça e só o lugar dele é comparado com a superfície: a malha da face
    /// escolhida pode ser mais grossa, e as alturas das duas não batem.
    fn serve(&self, p: P2) -> bool {
        if geo::dentro(self.regiao, p) {
            return true;
        }
        matches!(self.queda.contato(p, self.raio + self.sobremetal), Some((_, Some(c))) if geo::dentro(self.regiao, c))
    }

    /// Primeira posição que serve, de `a` para `b`, ao milésimo.
    fn comeco(&self, a: f64, b: f64, v: f64) -> Option<f64> {
        let em = |u: f64| self.serve(self.ponto(u, v));
        let n = ((b - a).abs() / (0.05 * self.raio)).ceil().max(1.) as usize;
        let k = (0..=n).find(|k| em(a + (b - a) * *k as f64 / n as f64))?;
        if k == 0 {
            return Some(a);
        }
        let (mut fora, mut dentro) = (a + (b - a) * (k - 1) as f64 / n as f64, a + (b - a) * k as f64 / n as f64);
        while (dentro - fora).abs() > 1e-3 {
            let m = 0.5 * (fora + dentro);
            if em(m) { dentro = m } else { fora = m }
        }
        Some(dentro)
    }

    /// Trechos úteis do passe `v`.
    fn trechos(&self, v: f64) -> Vec<(f64, f64)> {
        let (iu, iv) = if self.por_y { (1, 0) } else { (0, 1) };
        let mut us: Vec<f64> = vec![];
        for l in self.larga {
            for i in 0..l.len() {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                if (a[iv] > v) != (b[iv] > v) {
                    us.push(a[iu] + (b[iu] - a[iu]) * (v - a[iv]) / (b[iv] - a[iv]));
                }
            }
        }
        us.sort_by(f64::total_cmp);
        us.chunks_exact(2).filter_map(|p| Some((self.comeco(p[0], p[1], v)?, self.comeco(p[1], p[0], v)?))).filter(|p| p.1 - p.0 > 1e-3).collect()
    }

    /// Reta vista de cima, com a altura da ponta em cada ponto. `None` se passa por onde não há peça.
    fn descer(&self, a: P2, b: P2) -> Option<Vec<P3>> {
        let l = geo::dist(a, b);
        let em = |s: f64| -> Option<P3> {
            let p = [a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s];
            Some([p[0], p[1], self.ponta(p)?])
        };
        let n = (l / (0.25 * self.raio).max(0.05)).ceil().max(1.) as usize;
        let mut v = vec![(0., em(0.)?)];
        for k in 1..=n {
            let s = k as f64 / n as f64;
            let ultimo = v[v.len() - 1];
            self.refinar(&em, ultimo, (s, em(s)?), l, &mut v)?;
        }
        Some(enxugar(&v.into_iter().map(|x| x.1).collect::<Vec<_>>(), 0.25 * self.tolerancia))
    }

    /// Divide até a corda ficar a meia tolerância da altura certa.
    fn refinar(&self, em: &dyn Fn(f64) -> Option<P3>, a: (f64, P3), b: (f64, P3), l: f64, v: &mut Vec<(f64, P3)>) -> Option<()> {
        let mut longe = false;
        for k in [0.3, 0.5, 0.7] {
            let q = em(a.0 + (b.0 - a.0) * k)?;
            longe |= (q[2] - (a.1[2] + (b.1[2] - a.1[2]) * k)).abs() > 0.5 * self.tolerancia;
        }
        // parede em pé: a altura salta e só a distância limita
        if longe && (b.0 - a.0) * l > self.tolerancia.min(0.01) {
            let s = 0.5 * (a.0 + b.0);
            let meio = (s, em(s)?);
            self.refinar(em, a, meio, l, v)?;
            return self.refinar(em, meio, b, l, v);
        }
        v.push(b);
        Some(())
    }

    /// Posições dos passes, da menor até a maior. `passo` diz quanto pode andar a partir de cada uma.
    fn fileiras(&self, passo: impl Fn(f64) -> f64) -> Vec<f64> {
        let (Some((lo, hi)), Some((lo2, hi2))) = (geo::caixa(self.regiao), geo::caixa(self.larga)) else { return vec![] };
        let k = usize::from(!self.por_y);
        // primeira fileira que serve entre a região alargada e a própria superfície
        let limite = |mut fora: f64, mut dentro: f64| {
            for _ in 0..14 {
                let m = 0.5 * (fora + dentro);
                if self.trechos(m).is_empty() { fora = m } else { dentro = m }
            }
            dentro
        };
        let (a, b) = (limite(lo2[k], lo[k] + 1e-4), limite(hi2[k], hi[k] - 1e-4));
        let mut v = vec![a];
        while v[v.len() - 1] < b && v.len() <= TETO_PONTOS {
            let x = v[v.len() - 1];
            v.push((x + passo(x).max(1e-3)).min(b));
        }
        v
    }

    /// Vai e vem por todas as fileiras. Fileira vizinha é ligada por cima da própria superfície.
    fn vai_e_vem(&self, vs: &[f64]) -> Option<Vec<Vec<P3>>> {
        let mut out: Vec<Vec<P3>> = vec![];
        let (mut volta, mut pontos) = (false, 0);
        for (i, v) in vs.iter().enumerate() {
            let mut t = self.trechos(*v);
            if volta {
                t.reverse();
            }
            let perto = 2. * self.raio + if i > 0 { v - vs[i - 1] } else { 0. };
            for (a, b) in t {
                let (a, b) = if volta { (b, a) } else { (a, b) };
                let (a, b) = (self.ponto(a, *v), self.ponto(b, *v));
                let Some(l) = self.descer(a, b) else { continue };
                pontos += l.len();
                let liga = out.last().and_then(|x| x.last()).copied().map(|f| [f[0], f[1]]).filter(|f| geo::dist(*f, a) <= perto).and_then(|f| self.descer(f, a));
                match liga {
                    // só há ligação quando já existe uma linha
                    Some(j) => {
                        if let Some(x) = out.last_mut() {
                            x.extend(j.into_iter().skip(1));
                            x.extend(l.into_iter().skip(1));
                        }
                    }
                    None => out.push(l),
                }
            }
            volta = !volta;
            if pontos > TETO_PONTOS {
                return None;
            }
        }
        Some(out)
    }

    /// Todos os passes, na ordem de corte. `None` = pontos demais.
    pub fn passadas(&self) -> Option<Passadas> {
        // inclinação de lado de cada triângulo: faixa que ele ocupa e o quadrado do seno
        let k = usize::from(!self.por_y);
        let mut em_pe = false;
        let mut lados: Vec<(f64, f64, f64)> = vec![];
        for t in self.alvo {
            let Some(n) = normal(t).filter(|n| n[2] > 0.02) else { continue };
            if n[k].abs() > LATERAL_MAX {
                em_pe = true;
                continue;
            }
            let c = t.map(|p| p[k]);
            lados.push((c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]), n[k] * n[k]));
        }
        let p0 = passo_da_crista(self.raio, self.crista);
        // no plano inclinado de lado os passes se afastam por 1/√(1 − n²): o passo visto de cima encolhe
        let fino = |v: f64| p0 * (1. - lados.iter().filter(|x| x.0 < v + p0 + self.raio && x.1 > v - self.raio).map(|x| x.2).fold(0., f64::max)).sqrt();
        let acaba = self.vai_e_vem(&self.fileiras(fino))?;
        let z_min = acaba.iter().flatten().map(|p| p[2]).fold(f64::MAX, f64::min);
        let mut linhas = vec![];
        if let Some((topo, passe, lateral)) = self.camadas {
            let n = crate::operacoes::niveis(topo, z_min.min(topo), passe).len();
            if n > 1 {
                let base = self.vai_e_vem(&self.fileiras(|_| lateral))?;
                if base.iter().map(Vec::len).sum::<usize>().saturating_mul(n) > TETO_PONTOS {
                    return None;
                }
                let d = (topo - z_min) / n as f64;
                for k in (1..n).rev() {
                    linhas.extend(base.iter().flat_map(|l| abaixo_do_topo(l, k as f64 * d, topo)));
                }
            }
        }
        linhas.extend(acaba);
        Some(Passadas { linhas, z_min, em_pe })
    }
}

/// Linha erguida de `sobe`, só nos trechos que ainda encontram material.
fn abaixo_do_topo(l: &[P3], sobe: f64, topo: f64) -> Vec<Vec<P3>> {
    let mut out: Vec<Vec<P3>> = vec![];
    let mut aberto = false;
    for w in l.windows(2) {
        let (a, b) = ([w[0][0], w[0][1], w[0][2] + sobe], [w[1][0], w[1][1], w[1][2] + sobe]);
        if a[2].min(b[2]) >= topo - 1e-6 {
            aberto = false;
            continue;
        }
        match out.last_mut().filter(|_| aberto) {
            Some(x) => x.push(b),
            None => out.push(vec![a, b]),
        }
        aberto = true;
    }
    out
}

/// Tira os pontos do meio que estão a menos de `tol` da corda (todos na mesma reta vista de cima).
fn enxugar(l: &[P3], tol: f64) -> Vec<P3> {
    let mut out = vec![l[0]];
    let mut i = 0;
    while i + 1 < l.len() {
        let mut j = i + 1;
        while j + 1 < l.len() && j - i < 200 {
            let (a, b) = (l[i], l[j + 1]);
            let d = geo::dist([a[0], a[1]], [b[0], b[1]]).max(1e-12);
            let reto = l[i + 1..=j].iter().all(|p| {
                let k = geo::dist([a[0], a[1]], [p[0], p[1]]) / d;
                (p[2] - (a[2] + (b[2] - a[2]) * k)).abs() <= tol
            });
            if !reto {
                break;
            }
            j += 1;
        }
        out.push(l[j]);
        i = j;
    }
    out
}

/// Vista de cima dos triângulos virados para a ferramenta.
pub fn sombra(tris: &[[P3; 3]]) -> Regiao {
    let p: Vec<Laco> = tris.iter().filter(|t| normal(t).is_some_and(|n| n[2] > 1e-6)).map(|t| t.iter().map(|p| [p[0], p[1]]).collect()).collect();
    geo::somar(&p)
}

/// Primeiro ponto do segmento em que a esfera de raio `r` com a ponta no caminho entra na peça.
pub fn invade(q: &Queda, a: P3, b: P3, r: f64, folga: f64) -> Option<P3> {
    let menor = r - folga;
    if menor <= 0. {
        return None;
    }
    let l = geo::dist([a[0], a[1]], [b[0], b[1]]).max((a[2] - b[2]).abs());
    let n = (l / (0.1 * r).max(0.02)).ceil().max(1.) as usize;
    (0..=n).map(|k| k as f64 / n as f64).map(|s| [0, 1, 2].map(|e| a[e] + (b[e] - a[e]) * s)).find(|p| {
        // a esfera menor, com o mesmo centro, abaixo de onde ela pararia
        q.centro([p[0], p[1]], menor).is_some_and(|z| p[2] + r < z - 1e-6)
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Tampo plano de 40 × 20 que sobe `g` graus ao longo de Y (`por_y`) ou de X.
    fn rampa(g: f64, por_y: bool) -> Vec<[P3; 3]> {
        let t = g.to_radians().tan();
        let z = |x: f64, y: f64| 5. + t * if por_y { y } else { x };
        let q = [[0., 0.], [40., 0.], [40., 20.], [0., 20.]].map(|p: P2| [p[0], p[1], z(p[0], p[1])]);
        vec![[q[0], q[1], q[2]], [q[0], q[2], q[3]]]
    }

    #[test]
    fn crista_e_passo_sao_a_mesma_conta() {
        // r 3, h 0,02: p = 2·√(0,12 − 0,0004) = 0,69166
        let p = passo_da_crista(3., 0.02);
        assert!((p - 0.691_66).abs() < 1e-4, "{p}");
        assert!((crista(3., p) - 0.02).abs() < 1e-12);
    }

    #[test]
    fn esfera_encosta_em_face_aresta_e_vertice() {
        let t = rampa(30., false);
        let q = Queda::nova(&t, 3.);
        // face a 30°: centro = z do plano + r/cos 30° = 5 + 20·0,57735 + 3,4641 = 20,0111
        assert!((q.centro([20., 10.], 3.).unwrap() - 20.0111).abs() < 1e-3);
        let p = Queda::nova(&rampa(0., false), 3.);
        // ao lado da aresta de X = 40 (Z 5), a 1,8 mm: 5 + √(9 − 3,24) = 7,4
        assert!((p.centro([41.8, 10.], 3.).unwrap() - 7.4).abs() < 1e-9);
        // canto (40, 20) a 1,8 e 1,6: d² = 5,8, 5 + √3,2 = 6,78885
        assert!((p.centro([41.8, 21.6], 3.).unwrap() - 6.788_85).abs() < 1e-4);
        assert!(p.centro([43.1, 10.], 3.).is_none());
    }

    fn pedido<'a>(q: &'a Queda, t: &'a [[P3; 3]], r: &'a (Regiao, Regiao)) -> Pedido<'a> {
        Pedido { queda: q, regiao: &r.0, larga: &r.1, alvo: t, raio: 3., sobremetal: 0., crista: 0.02, por_y: false, tolerancia: 0.01, camadas: None }
    }

    fn regioes(t: &[[P3; 3]]) -> (Regiao, Regiao) {
        let r = sombra(t);
        let l = geo::deslocar(&r, 3.);
        (r, l)
    }

    #[test]
    fn passo_encolhe_na_ladeira_de_lado_e_nao_na_de_frente() {
        // 20 mm / 0,69166 = 28,9: 29 vãos no plano e na ladeira de frente
        // de lado a 45° o passo vira 0,69166·cos 45° = 0,48908, e a esfera começa 3·sen 45° = 2,1213 fora
        // da beira de baixo: 22,1213 / 0,48908 = 45,2, ou 46 vãos
        for (g, por_y, vaos) in [(0., false, 29), (45., false, 29), (45., true, 46)] {
            let t = rampa(g, por_y);
            let (q, r) = (Queda::nova(&t, 3.), regioes(&t));
            let p = pedido(&q, &t, &r).passadas().unwrap();
            assert_eq!(p.linhas.len(), 1, "fileiras vizinhas ficam ligadas");
            // cada passe cruza X = 20,3 uma vez
            let passes = p.linhas[0].windows(2).filter(|w| (w[0][0] - 20.3) * (w[1][0] - 20.3) < 0.).count();
            assert_eq!(passes, vaos + 1, "{g} {por_y}");
        }
    }

    #[test]
    fn na_beira_de_baixo_a_esfera_chega_ao_fim_da_ladeira() {
        // ladeira de 45° em X: a face termina em X = 0 e o centro da esfera tem de ir até −3·sen 45° = −2,1213
        let t = rampa(45., false);
        let (q, r) = (Queda::nova(&t, 3.), regioes(&t));
        let p = pedido(&q, &t, &r).passadas().unwrap();
        let x = p.linhas[0].iter().map(|p| p[0]).fold(f64::MAX, f64::min);
        assert!((x + 2.1213).abs() < 2e-3, "{x}");
        // contato em Z 5: centro em 5 + 3·cos 45°, ponta 3 abaixo = 4,1213
        assert!((p.z_min - 4.1213).abs() < 3e-3, "{}", p.z_min);
    }

    #[test]
    fn sobremetal_e_camadas() {
        let t = rampa(0., false);
        let (q, r) = (Queda::nova(&t, 4.), regioes(&t));
        // plano em 5 com 0,3 de sobra: a ponta anda em 5,3
        let p = Pedido { sobremetal: 0.3, ..pedido(&q, &t, &r) }.passadas().unwrap();
        assert!((p.z_min - 5.3).abs() < 1e-9);
        // topo em 8, passe 1: camadas em 7 e 6, e o acabamento em 5
        let p = Pedido { camadas: Some((8., 1., 2.4)), ..pedido(&q, &t, &r) }.passadas().unwrap();
        let zs: Vec<f64> = p.linhas.iter().map(|l| (l[0][2] * 1000.).round() / 1000.).collect();
        assert_eq!(zs, [7., 6., 5.]);
    }

    #[test]
    fn invasao_pega_o_que_passa_da_folga() {
        let t = rampa(0., false);
        let q = Queda::nova(&t, 3.);
        assert_eq!(invade(&q, [5., 5., 5.], [35., 5., 5.], 3., 0.02), None);
        assert_eq!(invade(&q, [5., 5., 4.99], [35., 5., 4.99], 3., 0.02), None);
        // desce de 5 a 4,9 em 30 mm: passa de 0,02 a partir de X = 11
        let p = invade(&q, [5., 5., 5.], [35., 5., 4.9], 3., 0.02).unwrap();
        assert!((p[0] - 11.).abs() < 0.4, "{p:?}");
    }
}
