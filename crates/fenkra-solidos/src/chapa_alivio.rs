// SPDX-License-Identifier: LGPL-2.1-or-later
//! Furos de alívio em série na alma (B582, ADR 0151). Recebe o contorno da face da alma e devolve centro e
//! diâmetro de cada furo:
//!
//! 1. o eixo da alma é a direção em que ela é mais comprida (eixo principal da área do contorno de fora), ou
//!    a linha de um sketch, que diz também onde a série começa e acaba (B625);
//! 2. os lugares se repartem no comprimento, por quantidade ou por passo;
//! 3. em cada lugar o centro é o meio da altura, e o diâmetro é a proporção pedida dela;
//! 4. o diâmetro diminui até o colar deixar a margem livre até a borda e até os furos que já existem.
//!
//! O diâmetro desce para o meio milímetro de baixo.

use super::{ev, Ctx, KernelError, SheetValues};
use crate::geo3d::{self, V3};
use fenkra_core::alivio_serie::SerieAlivio;
use fenkra_core::{Feature, Id, SmFlangedHole};
use std::cell::RefCell;

thread_local! {
    /// centros e diâmetros da última conta de cada comando, para o estado oposto da chapa ler
    static FEITOS: RefCell<Option<(Id, Vec<(V3, f64)>, usize)>> = const { RefCell::new(None) };
}

impl Ctx<'_> {
    /// Centro, sentido do colar e diâmetro de cada furo, com o aviso dos lugares que ficaram sem furo.
    ///
    /// A conta vale sempre no estado da chapa em que o comando foi feito: no outro estado as abas coplanares
    /// viram uma face só com a alma, e a altura sairia maior. Lá o documento é calculado até este comando no
    /// estado de origem, e os centros são levados.
    #[allow(clippy::type_complexity)]
    pub(super) fn furos_em_serie(&self, f: &Feature, h: &SmFlangedHole, regra: &SerieAlivio, sp: &SheetValues) -> Result<(Vec<(V3, V3, f64)>, Option<String>), String> {
        let k = |e: KernelError| e.0;
        let b = self.body(f.target).ok_or("o furo flangeado precisa de uma chapa")?.clone();
        let (furos, sem) = if f.flat_space == sp.flat { self.conta_serie(&b, f, h, regra, sp)? } else { self.serie_no_outro_estado(f)? };
        let mut v = vec![];
        for (c, d) in &furos {
            let c = self.map_point(*c, f.flat_space, sp.flat);
            let (on, n) = b.surface_near(c).map_err(k)?;
            v.push((on, if h.flip { n } else { geo3d::mul(n, -1.) }, *d));
        }
        FEITOS.with(|x| *x.borrow_mut() = Some((f.id, furos, sem)));
        let aviso = (sem > 0).then(|| format!("{sem} {} sem furo: ali não cabe o menor diâmetro com a margem pedida", if sem == 1 { "lugar da alma ficou" } else { "lugares da alma ficaram" }));
        Ok((v, aviso))
    }

    fn conta_serie(&self, b: &fenkra_kernel::Shape, f: &Feature, h: &SmFlangedHole, r: &SerieAlivio, sp: &SheetValues) -> Result<(Vec<(V3, f64)>, usize), String> {
        let k = |e: KernelError| e.0;
        let num = |s: &str, nome: &str| ev(s, &self.vars, nome);
        let divisao = if r.por_passo { Divisao::Passo(num(&r.passo, "passo dos furos")?) } else { Divisao::Quantidade(num(&r.n, "quantidade de furos")?.round().max(0.) as usize) };
        let linha = if h.points.is_empty() { Some(self.linha_da_serie(h)?) } else { None };
        let m = Medidas {
            linha: linha.map(|(a, b, _)| (a, b)),
            divisao,
            proporcao: num(&r.proporcao, "proporção do furo pela altura")?,
            margem: num(&r.margem, "margem dos furos")?,
            d_min: num(&r.d_min, "menor diâmetro")?,
            d_max: r.d_max.as_deref().map(|d| num(d, "maior diâmetro")).transpose()?,
            t: sp.t,
        };
        let (mut v, mut sem) = (vec![], 0);
        let mut faces = vec![];
        let mut cliques = vec![];
        for (i, q) in h.points.iter().enumerate() {
            cliques.push(self.ponto_na_face("furo flangeado", f, &format!("points.{i}"), *q, sp.flat)?);
        }
        if let Some((a, b, normal)) = linha {
            // a face da alma do lado da normal do sketch: o colar sai contra ela, como no furo flangeado por pontos
            cliques.push(geo3d::add(geo3d::mul(geo3d::add(a, b), 0.5), geo3d::mul(normal, 2. * sp.t)));
        }
        for q in cliques {
            let (on, n) = b.surface_near(q).map_err(k)?;
            if let Some((_, _, normal)) = linha {
                let d = geo3d::sub(q, on);
                let de_lado = geo3d::sub(d, geo3d::mul(normal, geo3d::dot(d, normal)));
                if geo3d::dot(n, normal) < 0.9999 || geo3d::dot(de_lado, de_lado).sqrt() > 0.01 {
                    return Err("a linha da série precisa ficar sobre a alma, num sketch paralelo a ela".into());
                }
            }
            // dois cliques na mesma alma valem um
            let face = b.face_index(on, 1e-3).map_err(k)?;
            if face.is_some() && faces.contains(&face) {
                continue;
            }
            faces.push(face);
            let contorno = b.face_copy(on).map_err(k)?.free_edges().map_err(k)?;
            if contorno.iter().flatten().any(|p| geo3d::dot(geo3d::sub(*p, on), n).abs() > 0.01) {
                return Err("a série de furos precisa de uma alma plana: a face clicada é curva".into());
            }
            let (furos, s) = serie(&contorno, n, &m)?;
            v.extend(furos);
            sem += s;
        }
        Ok((v, sem))
    }

    /// As pontas da linha do sketch que guia a série e a normal dele.
    fn linha_da_serie(&self, h: &SmFlangedHole) -> Result<(V3, V3, V3), String> {
        if self.doc.feature(h.sketch).is_none() {
            return Err("clique na alma da nervura, ou escolha um sketch com uma linha ao longo dela".into());
        }
        let (fr, sk) = &self.sketch(h.sketch)?;
        match sk.open.as_slice() {
            [c] if c.len() == 2 => Ok((fr.point(c[0][0], c[0][1]), fr.point(c[1][0], c[1][1]), fr.normal)),
            _ => Err("o sketch da série precisa de uma linha reta só, ao longo da alma".into()),
        }
    }

    fn serie_no_outro_estado(&self, f: &Feature) -> Result<(Vec<(V3, f64)>, usize), String> {
        let mut d = self.doc.clone();
        d.rollback = d.feature_index(f.id).map_or(d.features.len(), |i| i + 1);
        // o documento daqui já está com os valores da configuração ativa
        d.tabela.ativa.clear();
        if let Some(s) = d.sheet.as_mut() {
            s.flat = f.flat_space;
        }
        // linha de execução própria: a tabela de furos e as outras listas que juntam dados do cálculo em curso
        // não podem receber os comandos de novo
        let conta = move || {
            let r = super::recompute(&d);
            (FEITOS.with(|x| x.borrow_mut().take()), r.status)
        };
        let falhou = || "a alma não pôde ser medida no estado em que o comando foi feito".to_string();
        let (feito, status) = std::thread::Builder::new().stack_size(64 << 20).spawn(conta).map_err(|_| falhou())?.join().map_err(|_| falhou())?;
        match feito {
            Some((id, furos, sem)) if id == f.id => Ok((furos, sem)),
            _ => Err(status.get(&f.id).and_then(|s| s.message()).map_or_else(falhou, |m| m.to_string())),
        }
    }
}

/// Medidas já calculadas.
#[derive(Clone, Copy, Debug)]
pub struct Medidas {
    /// linha que guia a série; sem ela, o eixo da alma no comprimento todo
    pub linha: Option<(V3, V3)>,
    /// quantidade, ou passo em mm
    pub divisao: Divisao,
    pub proporcao: f64,
    pub margem: f64,
    pub d_min: f64,
    pub d_max: Option<f64>,
    /// espessura da chapa: o colar ocupa isso em volta do furo
    pub t: f64,
}

#[derive(Clone, Copy, Debug)]
pub enum Divisao {
    Quantidade(usize),
    Passo(f64),
}

/// Teto de furos de uma face: protege de um passo digitado pela metade.
const MAXIMO: usize = 500;

type P2 = [f64; 2];

/// Junta os trechos do contorno pelas pontas em laços fechados.
fn lacos(trechos: &[Vec<P2>]) -> Vec<Vec<P2>> {
    let perto = |a: P2, b: P2| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-3;
    let mut resto: Vec<Vec<P2>> = trechos.iter().filter(|t| t.len() >= 2).cloned().collect();
    let mut v = vec![];
    while let Some(mut laco) = resto.pop() {
        while !perto(laco[0], laco[laco.len() - 1]) {
            let fim = laco[laco.len() - 1];
            let Some(i) = resto.iter().position(|t| perto(t[0], fim) || perto(t[t.len() - 1], fim)) else { break };
            let mut t = resto.remove(i);
            if !perto(t[0], fim) {
                t.reverse();
            }
            laco.extend(t.into_iter().skip(1));
        }
        v.push(laco);
    }
    v
}

fn area(l: &[P2]) -> f64 {
    let o = l[0];
    (0..l.len()).map(|i| (l[i], l[(i + 1) % l.len()])).map(|(a, b)| ((a[0] - o[0]) * (b[1] - o[1]) - (b[0] - o[0]) * (a[1] - o[1])) / 2.).sum()
}

/// Ângulo do eixo principal da área do laço, em radianos.
fn eixo(l: &[P2]) -> f64 {
    let o = l[0];
    let (mut s, mut sx, mut sy, mut xx, mut yy, mut xy) = (0., 0., 0., 0., 0., 0.);
    for i in 0..l.len() {
        let (a, b) = (l[i], l[(i + 1) % l.len()]);
        let ([x0, y0], [x1, y1]) = ([a[0] - o[0], a[1] - o[1]], [b[0] - o[0], b[1] - o[1]]);
        let c = x0 * y1 - x1 * y0;
        s += c / 2.;
        sx += (x0 + x1) * c / 6.;
        sy += (y0 + y1) * c / 6.;
        xx += (x0 * x0 + x0 * x1 + x1 * x1) * c / 12.;
        yy += (y0 * y0 + y0 * y1 + y1 * y1) * c / 12.;
        xy += (x0 * y1 + 2. * x0 * y0 + 2. * x1 * y1 + x1 * y0) * c / 24.;
    }
    // no centro da área, e com o mesmo sinal qualquer que seja o sentido do laço
    let k = s.signum();
    let (mxx, myy, mxy) = ((xx - sx * sx / s) * k, (yy - sy * sy / s) * k, (xy - sx * sy / s) * k);
    if (2. * mxy).hypot(mxx - myy) > 0.02 * (mxx + myy) {
        return 0.5 * (2. * mxy).atan2(mxx - myy);
    }
    // quase quadrada: a área não escolhe direção, e vale o trecho reto mais comprido
    let maior = (0..l.len()).map(|i| (l[i], l[(i + 1) % l.len()])).map(|(a, b)| [b[0] - a[0], b[1] - a[1]]).max_by(|a, b| a[0].hypot(a[1]).total_cmp(&b[0].hypot(b[1]))).unwrap_or([1., 0.]);
    maior[1].atan2(maior[0])
}

fn ao_trecho(q: P2, a: P2, b: P2) -> f64 {
    let e = [b[0] - a[0], b[1] - a[1]];
    let t = (((q[0] - a[0]) * e[0] + (q[1] - a[1]) * e[1]) / (e[0] * e[0] + e[1] * e[1]).max(1e-18)).clamp(0., 1.);
    (q[0] - a[0] - e[0] * t).hypot(q[1] - a[1] - e[1] * t)
}

/// Centros e diâmetros na face de normal `n`, e quantos lugares ficaram sem furo por falta de espaço.
pub fn serie(contorno: &[Vec<V3>], n: V3, m: &Medidas) -> Result<(Vec<(V3, f64)>, usize), String> {
    if !(m.proporcao > 0. && m.proporcao < 1.) {
        return Err("a proporção do furo pela altura precisa ficar entre 0 e 1".into());
    }
    if m.margem < 0. || m.d_min <= 0. {
        return Err("a margem não pode ser negativa, e o menor diâmetro precisa ser maior que zero".into());
    }
    if m.d_max.is_some_and(|d| d < m.d_min) {
        return Err("o maior diâmetro precisa ser maior que o menor".into());
    }
    let origem = *contorno.iter().flatten().next().ok_or("a face da alma não tem contorno")?;
    let n = geo3d::unit(n).ok_or("a face da alma não tem normal")?;
    let u = geo3d::unit(geo3d::any_perp(n)).ok_or("a face da alma não tem normal")?;
    let w = fenkra_kernel::cross(n, u);
    let plano = |a: f64| -> (V3, V3) { (geo3d::add(geo3d::mul(u, a.cos()), geo3d::mul(w, a.sin())), geo3d::add(geo3d::mul(u, -a.sin()), geo3d::mul(w, a.cos()))) };
    let em = |x: V3, y: V3| -> Vec<Vec<P2>> { contorno.iter().map(|l| l.iter().map(|p| geo3d::sub(*p, origem)).map(|p| [geo3d::dot(p, x), geo3d::dot(p, y)]).collect()).collect() };
    let fora = |v: Vec<Vec<P2>>| v.into_iter().max_by(|a, b| area(a).abs().total_cmp(&area(b).abs()));

    let (x, y) = plano(0.);
    let l = fora(lacos(&em(x, y))).filter(|l| area(l).abs() > 1e-6).ok_or("a face da alma não tem contorno fechado")?;
    let (mut x, mut y) = match m.linha {
        Some((p, q)) => {
            let d = geo3d::sub(q, p);
            let x = geo3d::unit(geo3d::sub(d, geo3d::mul(n, geo3d::dot(d, n)))).ok_or("a linha da série tem comprimento zero")?;
            (x, fenkra_kernel::cross(n, x))
        }
        None => plano(eixo(&l)),
    };
    // sentido fixo, para a numeração não virar sozinha
    let maior = (0..3).max_by(|a, b| x[*a].abs().total_cmp(&x[*b].abs())).unwrap_or(0);
    if m.linha.is_none() && x[maior] < 0. {
        (x, y) = (geo3d::mul(x, -1.), geo3d::mul(y, -1.));
    }
    let trechos = em(x, y);
    let l = fora(lacos(&trechos)).ok_or("a face da alma não tem contorno fechado")?;
    let na_linha = |p: V3, e: V3| geo3d::dot(geo3d::sub(p, origem), e);
    let (a, b) = match m.linha {
        Some((p, q)) => (na_linha(p, x), na_linha(q, x)),
        None => l.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[0]), b.max(p[0]))),
    };
    let comprimento = b - a;
    let lugares: Vec<f64> = match m.divisao {
        Divisao::Quantidade(q) if !(1..=MAXIMO).contains(&q) => return Err(format!("a quantidade de furos precisa ficar entre 1 e {MAXIMO}")),
        // cada furo no meio da sua parte
        Divisao::Quantidade(q) => (0..q).map(|i| a + comprimento * (i as f64 + 0.5) / q as f64).collect(),
        Divisao::Passo(p) => {
            if p <= 1e-6 || comprimento / p > MAXIMO as f64 {
                return Err(format!("o passo precisa ser maior que zero e deixar no máximo {MAXIMO} furos na alma"));
            }
            let q = (comprimento / p + 1e-6).floor().max(1.);
            (0..q as usize).map(|i| (a + b) / 2. + p * (i as f64 - (q - 1.) / 2.)).collect()
        }
    };

    let mut furos: Vec<(P2, f64)> = vec![];
    let mut sem = 0;
    for s in lugares {
        // altura da alma: o maior vão do contorno de fora nesta reta
        let mut ys: Vec<f64> = (0..l.len())
            .map(|i| (l[i], l[(i + 1) % l.len()]))
            .filter(|(p, q)| (p[0] <= s) != (q[0] <= s))
            .map(|(p, q)| p[1] + (q[1] - p[1]) * (s - p[0]) / (q[0] - p[0]))
            .collect();
        ys.sort_by(f64::total_cmp);
        let vao = match m.linha {
            // o vão que a linha atravessa
            Some((p, _)) => {
                let y0 = na_linha(p, y);
                Some(ys.chunks_exact(2).find(|v| v[0] <= y0 && y0 <= v[1]).ok_or("a linha da série sai da alma: encurte a linha ou traga para dentro")?)
            }
            None => ys.chunks_exact(2).max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0]))),
        };
        let Some(v) = vao else {
            sem += 1;
            continue;
        };
        let (h, c) = (v[1] - v[0], [s, (v[0] + v[1]) / 2.]);
        let livre = trechos.iter().flat_map(|t| t.windows(2)).map(|w| ao_trecho(c, w[0], w[1])).fold(f64::MAX, f64::min);
        let d = (m.proporcao * h).min(2. * (livre - m.margem - m.t)).min(m.d_max.unwrap_or(f64::MAX));
        let d = (d * 2. + 1e-3).floor() / 2.;
        if d < m.d_min - 1e-9 {
            sem += 1;
            continue;
        }
        furos.push((c, d));
    }
    if furos.is_empty() {
        return Err("nenhum furo cabe na alma: diminua a margem ou o menor diâmetro, ou aumente a proporção".into());
    }
    for (i, w) in furos.windows(2).enumerate() {
        let ((p, d0), (q, d1)) = (w[0], w[1]);
        let vao = (p[0] - q[0]).hypot(p[1] - q[1]) - (d0 + d1) / 2. - 2. * m.t;
        if vao < m.margem - 1e-6 {
            return Err(format!("entre os furos {} e {} sobram {:.1} mm, menos que a margem de {:.1} mm: diminua a quantidade ou a proporção, ou aumente o passo", i + 1, i + 2, vao.max(0.), m.margem));
        }
    }
    let volta = |p: P2| geo3d::add(origem, geo3d::add(geo3d::mul(x, p[0]), geo3d::mul(y, p[1])));
    Ok((furos.into_iter().map(|(c, d)| (volta(c), d)).collect(), sem))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Alma de 300 que afina de 100 para 60, em quatro trechos fora de ordem.
    fn alma() -> Vec<Vec<V3>> {
        vec![
            vec![[0., -50., 1.], [300., -30., 1.]],
            vec![[0., 50., 1.], [300., 30., 1.]],
            vec![[300., 30., 1.], [300., -30., 1.]],
            vec![[0., -50., 1.], [0., 50., 1.]],
        ]
    }

    fn medidas(divisao: Divisao) -> Medidas {
        Medidas { linha: None, divisao, proporcao: 0.5, margem: 10., d_min: 10., d_max: None, t: 1. }
    }

    fn confere(v: &[(V3, f64)], quer: &[(f64, f64)]) {
        assert_eq!(v.len(), quer.len(), "{v:?}");
        for ((c, d), (x, dq)) in v.iter().zip(quer) {
            assert!((c[0] - x).abs() < 1e-6 && c[1].abs() < 1e-6 && (c[2] - 1.).abs() < 1e-9 && (d - dq).abs() < 1e-9, "{v:?}");
        }
    }

    #[test]
    fn diametro_segue_a_altura_da_alma() {
        // alturas em x = 50, 150 e 250: 100 − 40·x/300 = 93,33, 80 e 66,67; metade: 46,67, 40 e 33,33
        let (v, sem) = serie(&alma(), [0., 0., 1.], &medidas(Divisao::Quantidade(3))).unwrap();
        confere(&v, &[(50., 46.5), (150., 40.), (250., 33.)]);
        assert_eq!(sem, 0);
        // passo de 120: dois, centrados, em 90 e 210; alturas 88 e 72
        let (v, _) = serie(&alma(), [0., 0., -1.], &medidas(Divisao::Passo(120.))).unwrap();
        confere(&v, &[(90., 44.), (210., 36.)]);
        // teto de 35 mm
        let (v, _) = serie(&alma(), [0., 0., 1.], &Medidas { d_max: Some(35.), ..medidas(Divisao::Quantidade(3)) }).unwrap();
        confere(&v, &[(50., 35.), (150., 35.), (250., 33.)]);
    }

    /// B625: alma de base reta, de 100 a 60 em 300. O eixo principal dela é torto; a linha manda. Cinco furos
    /// em x = 30, 90, 150, 210 e 270: alturas 96, 88, 80, 72 e 64, e o diâmetro é a metade. O primeiro está a 30
    /// da borda x = 0: com 10 de margem e 1 de colar cabem 2 × (30 − 10 − 1) = 38, menos que 48.
    #[test]
    fn linha_do_sketch_guia_a_serie() {
        let p = [[0., 0., 1.], [300., 0., 1.], [300., 60., 1.], [0., 100., 1.]];
        let c: Vec<Vec<V3>> = (0..4).map(|i| vec![p[i], p[(i + 1) % 4]]).collect();
        // a linha pode estar na outra face da chapa
        let m = Medidas { linha: Some(([0., 30., 0.], [300., 30., 0.])), ..medidas(Divisao::Quantidade(5)) };
        let confere = |v: Vec<(V3, f64)>, quer: [(f64, f64, f64); 5]| {
            assert_eq!(v.len(), 5);
            for ((c, d), (x, y, dq)) in v.iter().zip(quer) {
                assert!((c[0] - x).abs() < 1e-6 && (c[1] - y).abs() < 1e-6 && (c[2] - 1.).abs() < 1e-9 && (d - dq).abs() < 1e-9, "{c:?} {d}");
            }
        };
        let (v, sem) = serie(&c, [0., 0., 1.], &m).unwrap();
        assert_eq!(sem, 0);
        confere(v, [(30., 48., 38.), (90., 44., 44.), (150., 40., 40.), (210., 36., 36.), (270., 32., 32.)]);
        let (v, _) = serie(&c, [0., 0., 1.], &Medidas { d_max: Some(40.), ..m }).unwrap();
        confere(v, [(30., 48., 38.), (90., 44., 40.), (150., 40., 40.), (210., 36., 36.), (270., 32., 32.)]);
        let e = serie(&c, [0., 0., 1.], &Medidas { linha: Some(([0., 30., 0.], [600., 30., 0.])), ..m }).unwrap_err();
        assert!(e.contains("sai da alma"), "{e}");
    }

    #[test]
    fn furo_de_rebite_e_vizinho_limitam() {
        // furo de rebite como losango de ponta em (150, 30): livre de 30; 2 × (30 − 10 − 1) = 38, menos que 40
        let mut c = alma();
        c.push(vec![[150., 30., 1.], [153., 33., 1.], [150., 36., 1.], [147., 33., 1.], [150., 30., 1.]]);
        let (v, _) = serie(&c, [0., 0., 1.], &medidas(Divisao::Quantidade(3))).unwrap();
        confere(&v, &[(50., 46.5), (150., 38.), (250., 33.)]);
        // seis furos a cada 50: entre o segundo e o terceiro sobram 50 − (45 + 41,5)/2 − 2 = 4,75 mm
        let e = serie(&alma(), [0., 0., 1.], &medidas(Divisao::Quantidade(6))).unwrap_err();
        assert!(e.contains("entre os furos 2 e 3"), "{e}");
        // menor diâmetro acima do que cabe na ponta fina: um lugar fica sem furo
        let (v, sem) = serie(&alma(), [0., 0., 1.], &Medidas { d_min: 35., ..medidas(Divisao::Quantidade(3)) }).unwrap();
        assert_eq!((v.len(), sem), (2, 1));
        assert!(serie(&alma(), [0., 0., 1.], &Medidas { proporcao: 1.2, ..medidas(Divisao::Quantidade(3)) }).is_err());
    }
}
