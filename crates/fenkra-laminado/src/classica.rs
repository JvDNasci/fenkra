// SPDX-License-Identifier: LGPL-2.1-or-later
//! Teoria clássica de laminados: rigidez ABD, módulos equivalentes e tensão em cada camada.
//!
//! Hipóteses: placa fina, camadas coladas sem escorregar, material elástico, sem cisalhamento
//! transversal. O plano de referência é o meio da espessura; z cresce do molde para fora.
//! Não vê delaminação, borda livre, furo, flambagem, temperatura nem umidade.

use crate::Material;

pub type M3 = [[f64; 3]; 3];

/// Camada de uma pilha, com o ângulo em graus a partir do 0° do laminado.
#[derive(Clone, Debug, PartialEq)]
pub struct Lamina {
    pub material: Material,
    pub angulo: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rigidez {
    /// N/mm
    pub a: M3,
    /// N
    pub b: M3,
    /// N·mm
    pub d: M3,
    pub espessura: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Equivalente {
    pub ex: f64,
    pub ey: f64,
    pub gxy: f64,
    pub nuxy: f64,
}

/// Tensão nas direções da camada na face mais solicitada, e quanto a carga pode crescer.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Criterio {
    /// σ1, σ2 e τ12, MPa
    pub tensao: [f64; 3],
    /// por quanto multiplicar a carga até o critério de Tsai-Wu; `None` sem resistências
    pub tsai_wu: Option<f64>,
    /// idem pela tensão máxima
    pub maxima: Option<f64>,
}

/// Uma pilha pronta para a conta.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Laminado {
    pub laminas: Vec<Lamina>,
}

/// Rigidez da camada nas direções dela: Q11, Q22, Q12, Q66.
fn reduzida(m: &Material) -> [f64; 4] {
    let nu21 = m.nu12 * m.e2 / m.e1;
    let k = 1. / (1. - m.nu12 * nu21);
    [m.e1 * k, m.e2 * k, m.nu12 * m.e2 * k, m.g12]
}

/// Rigidez da camada girada para as direções do laminado.
pub fn girada(m: &Material, graus: f64) -> M3 {
    let [q11, q22, q12, q66] = reduzida(m);
    let (s, c) = graus.to_radians().sin_cos();
    let (c2, s2, cs) = (c * c, s * s, c * s);
    let a = q11 * c2 * c2 + 2. * (q12 + 2. * q66) * c2 * s2 + q22 * s2 * s2;
    let b = q11 * s2 * s2 + 2. * (q12 + 2. * q66) * c2 * s2 + q22 * c2 * c2;
    let d = (q11 + q22 - 4. * q66) * c2 * s2 + q12 * (c2 * c2 + s2 * s2);
    let g = (q11 + q22 - 2. * q12 - 2. * q66) * c2 * s2 + q66 * (c2 * c2 + s2 * s2);
    let e = (q11 - q12 - 2. * q66) * c2 * cs - (q22 - q12 - 2. * q66) * s2 * cs;
    let f = (q11 - q12 - 2. * q66) * s2 * cs - (q22 - q12 - 2. * q66) * c2 * cs;
    [[a, d, e], [d, b, f], [e, f, g]]
}

/// Inversa por eliminação com pivô; `None` se a matriz for singular.
fn inversa<const N: usize>(mut m: [[f64; N]; N]) -> Option<[[f64; N]; N]> {
    let mut r = [[0.; N]; N];
    for (i, l) in r.iter_mut().enumerate() {
        l[i] = 1.;
    }
    // A e D têm ordens de grandeza diferentes: o pivô se compara com a própria linha
    let escala = m.map(|l| l.iter().fold(0f64, |a, b| a.max(b.abs())));
    for k in 0..N {
        let p = (k..N).max_by(|i, j| (m[*i][k].abs() / escala[*i].max(1e-300)).total_cmp(&(m[*j][k].abs() / escala[*j].max(1e-300))))?;
        if m[p][k].abs() <= 1e-13 * escala[p] {
            return None;
        }
        if p != k {
            m.swap(p, k);
            r.swap(p, k);
        }
        let piv = m[k][k];
        for j in 0..N {
            m[k][j] /= piv;
            r[k][j] /= piv;
        }
        for i in 0..N {
            let f = m[i][k];
            if i == k || f == 0. {
                continue;
            }
            for j in 0..N {
                m[i][j] -= f * m[k][j];
                r[i][j] -= f * r[k][j];
            }
        }
    }
    Some(r)
}

impl Laminado {
    pub fn espessura(&self) -> f64 {
        self.laminas.iter().map(|l| l.material.espessura).sum()
    }

    /// Alturas das faces das camadas, a partir do meio.
    fn alturas(&self) -> Vec<f64> {
        let mut z = -self.espessura() / 2.;
        let mut v = vec![z];
        for l in &self.laminas {
            z += l.material.espessura;
            v.push(z);
        }
        v
    }

    pub fn rigidez(&self) -> Rigidez {
        let mut r = Rigidez { espessura: self.espessura(), ..Default::default() };
        for (l, z) in self.laminas.iter().zip(self.alturas().windows(2)) {
            let q = girada(&l.material, l.angulo);
            let (p, s) = (z[0], z[1]);
            for i in 0..3 {
                for j in 0..3 {
                    r.a[i][j] += q[i][j] * (s - p);
                    r.b[i][j] += q[i][j] * (s * s - p * p) / 2.;
                    r.d[i][j] += q[i][j] * (s.powi(3) - p.powi(3)) / 3.;
                }
            }
        }
        r
    }

    /// Tensão em cada camada sob forças `n` (N/mm) e momentos `m` (N·mm/mm) por largura.
    pub fn conferir(&self, n: [f64; 3], m: [f64; 3]) -> Option<Vec<Criterio>> {
        let inv = self.rigidez().flexibilidade()?;
        let carga = [n[0], n[1], n[2], m[0], m[1], m[2]];
        let x: [f64; 6] = std::array::from_fn(|i| (0..6).map(|j| inv[i][j] * carga[j]).sum());
        let z = self.alturas();
        Some(
            self.laminas
                .iter()
                .enumerate()
                .map(|(i, l)| {
                    let na_altura = |z: f64| {
                        let e: [f64; 3] = std::array::from_fn(|k| x[k] + z * x[k + 3]);
                        let q = girada(&l.material, l.angulo);
                        let s: [f64; 3] = std::array::from_fn(|k| (0..3).map(|j| q[k][j] * e[j]).sum());
                        criterio(&l.material, nas_fibras(s, l.angulo))
                    };
                    let (a, b) = (na_altura(z[i]), na_altura(z[i + 1]));
                    // a face que falha antes; sem resistências, a de maior tensão
                    let pior = match (a.tsai_wu, b.tsai_wu) {
                        (Some(x), Some(y)) => x <= y,
                        _ => a.tensao[0].abs() >= b.tensao[0].abs(),
                    };
                    if pior { a } else { b }
                })
                .collect(),
        )
    }
}

impl Rigidez {
    /// Inversa da matriz 6×6: deformação e curvatura por força e momento.
    pub fn flexibilidade(&self) -> Option<[[f64; 6]; 6]> {
        let mut m = [[0.; 6]; 6];
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] = self.a[i][j];
                m[i][j + 3] = self.b[i][j];
                m[i + 3][j] = self.b[i][j];
                m[i + 3][j + 3] = self.d[i][j];
            }
        }
        inversa(m)
    }

    /// Módulos de uma placa homogênea que estica igual, com o laminado livre para empenar.
    pub fn equivalente(&self) -> Option<Equivalente> {
        let f = self.flexibilidade()?;
        let h = self.espessura;
        Some(Equivalente { ex: 1. / (h * f[0][0]), ey: 1. / (h * f[1][1]), gxy: 1. / (h * f[2][2]), nuxy: -f[0][1] / f[0][0] })
    }

    /// Puxar não curva a placa (B desprezível).
    pub fn sem_empeno(&self) -> bool {
        let ref_a = self.a[0][0].max(self.a[1][1]) * self.espessura;
        self.b.iter().flatten().all(|v| v.abs() <= 1e-9 * ref_a)
    }
}

/// Tensão do laminado (σx, σy, τxy) nas direções da camada.
fn nas_fibras(s: [f64; 3], graus: f64) -> [f64; 3] {
    let (sn, c) = graus.to_radians().sin_cos();
    [
        c * c * s[0] + sn * sn * s[1] + 2. * c * sn * s[2],
        sn * sn * s[0] + c * c * s[1] - 2. * c * sn * s[2],
        c * sn * (s[1] - s[0]) + (c * c - sn * sn) * s[2],
    ]
}

/// Quanto a tensão pode crescer até cada critério. O termo cruzado de Tsai-Wu usa −½, o valor de
/// costume quando não há ensaio em duas direções.
pub fn criterio(m: &Material, t: [f64; 3]) -> Criterio {
    if !m.tem_resistencia() {
        return Criterio { tensao: t, ..Default::default() };
    }
    let [s1, s2, t12] = t;
    let (f1, f2) = (1. / m.xt - 1. / m.xc, 1. / m.yt - 1. / m.yc);
    let (f11, f22, f66) = (1. / (m.xt * m.xc), 1. / (m.yt * m.yc), 1. / (m.s12 * m.s12));
    let f12 = -0.5 * (f11 * f22).sqrt();
    let a = f11 * s1 * s1 + f22 * s2 * s2 + f66 * t12 * t12 + 2. * f12 * s1 * s2;
    let b = f1 * s1 + f2 * s2;
    let tsai = if a > 0. { (-b + (b * b + 4. * a).sqrt()) / (2. * a) } else { f64::INFINITY };
    let razao = |v: f64, tr: f64, co: f64| if v == 0. { f64::INFINITY } else if v > 0. { tr / v } else { co / -v };
    let maxima = razao(s1, m.xt, m.xc).min(razao(s2, m.yt, m.yc)).min(razao(t12, m.s12, m.s12));
    Criterio { tensao: t, tsai_wu: Some(tsai), maxima: Some(maxima) }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Material de conta fácil: E1 = 100 GPa, E2 = 10 GPa, ν12 = 0,3, G12 = 5 GPa.
    /// ν21 = 0,03 e 1 − ν12·ν21 = 0,991, então
    /// Q11 = 100000/0,991 = 100908,1736; Q22 = 10090,8174; Q12 = 0,3·10090,8174 = 3027,2452; Q66 = 5000.
    fn mat(t: f64) -> Material {
        Material { nome: "conta".into(), e1: 100_000., e2: 10_000., g12: 5_000., nu12: 0.3, espessura: t, densidade: 1.5, ..Default::default() }
    }
    fn pilha(ang: &[f64], t: f64) -> Laminado {
        Laminado { laminas: ang.iter().map(|a| Lamina { material: mat(t), angulo: *a }).collect() }
    }
    fn perto(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} contra {b}");
    }

    /// [0/45/−45/90]s com 8 camadas de 0,125 mm (h = 1 mm). À mão, pelos invariantes de Tsai e Pagano:
    /// U1 = (3·Q11 + 3·Q22 + 2·Q12 + 4·Q66)/8 = 359051,46/8 = 44881,43
    /// U4 = (Q11 + Q22 + 6·Q12 − 4·Q66)/8 = 109162,46/8 = 13645,31
    /// Quase isotrópico: A11 = A22 = U1·h, A12 = U4·h, A66 = (U1 − U4)/2·h = 15618,06, A16 = A26 = B = 0.
    /// E equivalente = (U1² − U4²)/U1 = 40732,9 MPa e ν = U4/U1 = 0,30403.
    #[test]
    fn quase_isotropico_confere_com_a_conta_a_mao() {
        let r = pilha(&[0., 45., -45., 90., 90., -45., 45., 0.], 0.125).rigidez();
        perto(r.espessura, 1., 1e-12);
        perto(r.a[0][0], 44_881.43, 0.01);
        perto(r.a[1][1], 44_881.43, 0.01);
        perto(r.a[0][1], 13_645.31, 0.01);
        perto(r.a[2][2], 15_618.06, 0.01);
        perto(r.a[0][2], 0., 1e-6);
        perto(r.a[1][2], 0., 1e-6);
        assert!(r.sem_empeno(), "{:?}", r.b);
        let e = r.equivalente().unwrap();
        perto(e.ex, 40_732.9, 0.2);
        perto(e.ey, 40_732.9, 0.2);
        perto(e.nuxy, 0.304_03, 1e-4);
        perto(e.gxy, 15_618.06, 0.01);
        // na flexão a ordem conta: a camada de fora é 0°, então D11 > D22, e o ±45 deixa um D16
        assert!(r.d[0][0] > r.d[1][1] && r.d[0][2] > 0.);
    }

    /// [0/90]s com camadas de 1 mm: 0° em z de 1 a 2 e de −2 a −1, 90° entre −1 e 1.
    /// D11 = ⅔·(Q11·(8 − 1) + Q22·1) = ⅔·(706357,22 + 10090,82) = 477632,02
    /// D22 = ⅔·(Q22·7 + Q11) = ⅔·(70635,72 + 100908,17) = 114362,60
    /// D12 = Q12·h³/12 = 3027,2452·64/12 = 16145,31; D66 = 5000·64/12 = 26666,67.
    #[test]
    fn flexao_do_cruzado_simetrico() {
        let r = pilha(&[0., 90., 90., 0.], 1.).rigidez();
        perto(r.d[0][0], 477_632.02, 0.05);
        perto(r.d[1][1], 114_362.60, 0.05);
        perto(r.d[0][1], 16_145.31, 0.05);
        perto(r.d[2][2], 26_666.67, 0.05);
        assert!(r.sem_empeno());
    }

    /// [0/90] com 1 mm cada: B11 = ½·(Q11·(0 − 1) + Q22·(1 − 0)) = −45408,68 = −B22; B12 = B66 = 0.
    #[test]
    fn cruzado_sem_simetria_empena() {
        let r = pilha(&[0., 90.], 1.).rigidez();
        perto(r.b[0][0], -45_408.68, 0.01);
        perto(r.b[1][1], 45_408.68, 0.01);
        perto(r.b[0][1], 0., 1e-9);
        perto(r.b[2][2], 0., 1e-9);
        assert!(!r.sem_empeno());
        // livre para empenar ele estica mais do que preso: E cai abaixo do da média
        assert!(r.equivalente().unwrap().ex < pilha(&[0., 90., 90., 0.], 0.5).rigidez().equivalente().unwrap().ex);
    }

    /// Camada única a 45°: 1/Ex = ¼·(1/E1 + 1/E2 + 1/G12 − 2·ν12/E1) = ¼·(1e−5 + 1e−4 + 2e−4 − 6e−6)
    /// = 7,6e−5, ou Ex = 13157,89 MPa. Puxada com 10 MPa: σ1 = σ2 = 5 e τ12 = −5 MPa.
    #[test]
    fn camada_a_45_graus() {
        let l = pilha(&[45.], 2.);
        perto(l.rigidez().equivalente().unwrap().ex, 13_157.89, 0.01);
        let t = l.conferir([20., 0., 0.], [0.; 3]).unwrap()[0].tensao;
        for (a, b) in t.iter().zip([5., 5., -5.]) {
            perto(*a, b, 1e-9);
        }
    }

    /// Viga de uma camada: M = 1 N·mm/mm em 2 mm dá σ = 6M/h² = 1,5 MPa na face.
    #[test]
    fn flexao_simples() {
        let t = pilha(&[0.], 2.).conferir([0.; 3], [1., 0., 0.]).unwrap()[0].tensao;
        perto(t[0].abs(), 1.5, 1e-9);
    }

    /// Na tração pura até Xt os dois critérios dão 1; com metade da tensão, 2 pela tensão máxima.
    /// Tsai-Wu com σ1 = Xt/2: a = 1/(4)·Xt/Xc, b = ½·(1 − Xt/Xc); com Xt = Xc sobra R = 2.
    #[test]
    fn criterios_fecham_no_limite() {
        let m = Material { xt: 1500., xc: 1500., yt: 50., yc: 200., s12: 80., ..mat(1.) };
        for s in [[1500., 0., 0.], [-1500., 0., 0.], [0., 50., 0.], [0., -200., 0.], [0., 0., 80.], [0., 0., -80.]] {
            let c = criterio(&m, s);
            perto(c.tsai_wu.unwrap(), 1., 1e-9);
            perto(c.maxima.unwrap(), 1., 1e-9);
        }
        perto(criterio(&m, [750., 0., 0.]).tsai_wu.unwrap(), 2., 1e-9);
        assert_eq!(criterio(&mat(1.), [1., 0., 0.]).tsai_wu, None);
        assert_eq!(criterio(&m, [0.; 3]).tsai_wu, Some(f64::INFINITY));
    }

    /// Exemplo de livro-texto de compósitos (A. Kaw, *Mechanics of Composite Materials*): [0/30/−45] de
    /// grafite/epóxi, E1 = 181 GPa, E2 = 10,3 GPa, ν12 = 0,28, G12 = 7,17 GPa, camadas de 5 mm, sem
    /// simetria. Ordem das entradas: 11, 22, 12, 16, 26, 66.
    #[test]
    fn exemplo_de_livro_sem_simetria() {
        let m = Material { e1: 181_000., e2: 10_300., g12: 7_170., nu12: 0.28, ..mat(5.) };
        let r = Laminado { laminas: [0., 30., -45.].iter().map(|a| Lamina { material: m.clone(), angulo: *a }).collect() }.rigidez();
        let seis = |q: M3| [q[0][0], q[1][1], q[0][1], q[0][2], q[1][2], q[2][2]];
        for (matriz, esperado) in [
            (r.a, [1.739e6, 4.533e5, 3.884e5, 5.663e4, -1.141e5, 4.525e5]),
            (r.b, [-3.129e6, 1.158e6, 9.855e5, -1.072e6, -1.072e6, 9.855e5]),
            (r.d, [3.343e7, 9.320e6, 6.461e6, -5.240e6, -5.596e6, 7.663e6]),
        ] {
            for (a, b) in seis(matriz).iter().zip(esperado) {
                perto(*a, b, 1e-3 * b.abs());
            }
        }
    }

    #[test]
    fn pilha_vazia_nao_tem_conta() {
        assert!(Laminado::default().rigidez().equivalente().is_none());
        assert!(Laminado::default().conferir([1., 0., 0.], [0.; 3]).is_none());
    }
}
