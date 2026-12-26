// SPDX-License-Identifier: LGPL-2.1-or-later
//! B192: as cotas determinam a peça? Conta feita por direção, sem kernel.
//!
//! Em cada direção das referências (A, B, C) as faces planas e os eixos dos furos são **posições** ao
//! longo de uma reta. Uma cota linear liga duas posições; a chamada do furo liga a boca ao fundo e ao
//! rebaixo. Se, partindo da referência, dá para chegar a todas as posições, nada falta. Se uma cota
//! liga duas posições que já estavam ligadas, ela repete uma medida (cadeia fechada).
//!
//! O que esta conta não alcança (faces livres, faces redondas que não são furo nem filete, faces
//! inclinadas sem nota) sai em [`Conferencia::a_conferir`]: a peça só é dada como determinada quando
//! não sobra nada nessa lista.

use super::*;

pub(super) const FACE: &str = "face sem cota de distância";
pub(super) const FURO: &str = "furo sem cota de posição";
const DIAMETRO: &str = "furo sem diâmetro";
const SEM_BASE: &str = "furo sem duas referências para localizar";
const INCLINADA: &str = "face inclinada sem nota de chanfro";
const REDONDA: &str = "face redonda: cote o raio e o centro";
const LIVRE: &str = "face curva: confira a forma";

/// Todos os motivos, para a interface traduzir.
pub const MOTIVOS: [&str; 7] = [FACE, FURO, DIAMETRO, SEM_BASE, INCLINADA, REDONDA, LIVRE];

/// Algo que as cotas não determinam, com o lugar no 3D.
#[derive(Clone, Debug, PartialEq)]
pub struct Pendencia {
    pub motivo: &'static str,
    pub ponto: V3,
}

/// Resultado da conferência.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Conferencia {
    pub faltam: Vec<Pendencia>,
    /// nomes das cotas que repetem uma medida já determinada
    pub sobram: Vec<String>,
    pub a_conferir: Vec<Pendencia>,
}

impl Conferencia {
    pub fn determina(&self) -> bool {
        self.faltam.is_empty() && self.a_conferir.is_empty()
    }
}

pub(super) struct No {
    pub altura: f64,
    pub ponto: V3,
    pub motivo: &'static str,
}

/// Posições ao longo de uma direção e o que já está ligado por cota.
pub(super) struct Direcao {
    pub normal: V3,
    pub nos: Vec<No>,
    pai: Vec<usize>,
    tol: f64,
}

impl Direcao {
    fn nova(normal: V3, tol: f64) -> Self {
        Direcao { normal, nos: vec![], pai: vec![], tol }
    }

    fn acha(&self, h: f64) -> Option<usize> {
        self.nos.iter().position(|n| (n.altura - h).abs() < self.tol)
    }

    pub fn no(&mut self, ponto: V3, motivo: &'static str) -> usize {
        let altura = dot(ponto, self.normal);
        self.acha(altura).unwrap_or_else(|| {
            self.nos.push(No { altura, ponto, motivo });
            self.pai.push(self.pai.len());
            self.pai.len() - 1
        })
    }

    fn raiz(&self, mut i: usize) -> usize {
        while self.pai[i] != i {
            i = self.pai[i];
        }
        i
    }

    pub fn ligados(&self, a: usize, b: usize) -> bool {
        self.raiz(a) == self.raiz(b)
    }

    /// Liga as duas posições; falso quando já estavam ligadas.
    fn unir(&mut self, a: usize, b: usize) -> bool {
        let (a, b) = (self.raiz(a), self.raiz(b));
        self.pai[a] = b;
        a != b
    }
}

/// O que a peça tem para cotar.
#[derive(Clone, Debug, Default)]
pub struct Medidas {
    pub drf: Vec<PlanoRef>,
    /// normal e ponto de cada face plana
    pub planos: Vec<(V3, V3)>,
    pub furos: Vec<GrupoFuros>,
    /// normal e ponto das faces de chanfro
    pub chanfros: Vec<(V3, V3)>,
    /// raio e ponto de cada filete
    pub filetes: Vec<(f64, V3)>,
    /// faces redondas sem furo nem filete
    pub redondas: Vec<V3>,
    pub livres: Vec<V3>,
    pub tol: f64,
}

fn paralelo(a: V3, b: V3) -> bool {
    dot(a, b).abs() > 1. - 1e-6
}

fn perpendicular(a: V3, b: V3) -> bool {
    dot(a, b).abs() < 1e-3
}

/// Distância de `p` à reta por `o` na direção unitária `d`.
fn ate_a_reta(p: V3, o: V3, d: V3) -> f64 {
    let v = mais(sub(p, o), d, -dot(sub(p, o), d));
    dot(v, v).sqrt()
}

impl Medidas {
    /// Classifica as faces do corpo. `rec` dá os filetes e os chanfros pelos números das faces.
    pub(super) fn do_corpo(drf: Vec<PlanoRef>, faces: &[FaceInfo], rec: &reconhece::Reconhecimento, furos: Vec<GrupoFuros>, tol: f64) -> Self {
        let mut m = Medidas { drf, furos, tol, ..Default::default() };
        let raio = |i: usize| rec.encontradas.iter().find(|e| e.tipo == Tipo::Filete && e.faces.contains(&i)).map(|e| e.medida);
        let chanfro = |i: usize| rec.encontradas.iter().any(|e| e.tipo == Tipo::Chanfro && e.faces.contains(&i));
        for (i, f) in faces.iter().enumerate().filter(|(_, f)| f.area > 0.) {
            let n = unit(f.dir);
            let no_eixo = |f: &FaceInfo| {
                m.furos.iter().any(|g| {
                    let alcance = 2. * g.diametro.max(g.rebaixo.map_or(0., |x| x.0)).max(g.escareado.map_or(0., |x| x.0));
                    paralelo(g.eixo, n) && g.bocas.iter().any(|b| ate_a_reta(f.point, *b, g.eixo) < alcance)
                })
            };
            // tolerância folgada: o ponto da face vem da malha do kernel
            let do_furo = |f: &FaceInfo| m.furos.iter().any(|g| paralelo(g.eixo, n) && g.bocas.iter().any(|b| [Some(g.diametro), g.rebaixo.map(|x| x.0)].into_iter().flatten().any(|d| (ate_a_reta(f.point, *b, g.eixo) - d / 2.).abs() < 1e-3)));
            match f.kind {
                0 if chanfro(i) => m.chanfros.push((n, f.point)),
                0 => m.planos.push((n, f.point)),
                1 if do_furo(f) => {}
                1 => match raio(i) {
                    Some(r) => m.filetes.push((r, f.point)),
                    None => m.redondas.push(f.point),
                },
                // cone na boca (escareado) ou no fundo (ponta da broca)
                2 if no_eixo(f) => {}
                _ => m.livres.push(f.point),
            }
        }
        m
    }

    /// Uma lista de posições por referência; a posição 0 é a própria referência.
    pub(super) fn direcoes(&self) -> Vec<Direcao> {
        self.drf
            .iter()
            .map(|r| {
                let mut d = Direcao::nova(r.normal, self.tol * 10.);
                d.no(r.ponto, FACE);
                for (_, p) in self.planos.iter().filter(|(n, _)| paralelo(*n, r.normal)) {
                    d.no(*p, FACE);
                }
                for g in self.furos.iter().filter(|g| perpendicular(g.eixo, r.normal)) {
                    for b in &g.bocas {
                        d.no(*b, FURO);
                    }
                }
                d
            })
            .collect()
    }

    /// A chamada do furo dá a profundidade e o rebaixo: liga a boca ao fundo, se os dois são faces.
    pub(super) fn ligar_chamada(&self, dirs: &mut [Direcao], g: &GrupoFuros) {
        for d in dirs.iter_mut().filter(|d| paralelo(d.normal, g.eixo)) {
            for b in &g.bocas {
                for prof in [g.cego, g.rebaixo.map(|x| x.1)].into_iter().flatten() {
                    let (h0, h1) = (dot(*b, d.normal), dot(mais(*b, g.eixo, prof), d.normal));
                    if let (Some(i), Some(j)) = (d.acha(h0), d.acha(h1)) {
                        d.unir(i, j);
                    }
                }
            }
        }
    }
}

/// Põe a cota nas direções. `Some(falso)`: repete medida já determinada. `None`: não é cota que ligue
/// posições nas direções das referências.
pub(super) fn ligar_cota(dirs: &mut [Direcao], p: &Pmi) -> Option<bool> {
    let (PmiKind::Linear, [a, b, ..]) = (&p.kind, p.anchors.as_slice()) else { return None };
    let v = sub(*b, *a);
    if dot(v, v) < 1e-18 {
        return None;
    }
    let d = dirs.iter_mut().find(|d| paralelo(d.normal, unit(v)))?;
    let (i, j) = (d.no(*a, FACE), d.no(*b, FACE));
    Some(d.unir(i, j))
}

/// A anotação é a chamada de diâmetro deste grupo?
fn chama(p: &Pmi, g: &GrupoFuros) -> bool {
    matches!(p.kind, PmiKind::Diameter) && p.measure(&p.anchors).is_some_and(|m| (m - g.diametro).abs() < 1e-3) && p.anchors.first().is_some_and(|a| g.bocas.iter().any(|b| ate_a_reta(*a, *b, g.eixo) < 1e-3))
}

/// Confere as anotações contra a peça. Lê só as âncoras das cotas, e não quem as criou: vale também
/// para as cotas feitas à mão.
pub fn conferir_medidas(m: &Medidas, pmi: &[Pmi]) -> Conferencia {
    let mut c = Conferencia::default();
    let mut dirs = m.direcoes();
    for g in &m.furos {
        if pmi.iter().any(|p| chama(p, g)) {
            m.ligar_chamada(&mut dirs, g);
        } else {
            c.faltam.push(Pendencia { motivo: DIAMETRO, ponto: g.bocas[0] });
        }
        if m.drf.iter().filter(|r| perpendicular(r.normal, g.eixo)).count() < 2 {
            c.a_conferir.push(Pendencia { motivo: SEM_BASE, ponto: g.bocas[0] });
        }
    }
    for p in pmi {
        if ligar_cota(&mut dirs, p) == Some(false) {
            c.sobram.push(p.name.clone());
        }
    }
    for d in &dirs {
        c.faltam.extend((1..d.nos.len()).filter(|i| !d.ligados(*i, 0)).map(|i| Pendencia { motivo: d.nos[i].motivo, ponto: d.nos[i].ponto }));
    }
    let nota_na_face = |n: V3, o: V3| pmi.iter().any(|p| matches!(p.kind, PmiKind::Note) && p.anchors.first().is_some_and(|a| dot(sub(*a, o), n).abs() < 1e-3));
    for (n, o) in &m.chanfros {
        if !nota_na_face(*n, *o) {
            c.a_conferir.push(Pendencia { motivo: INCLINADA, ponto: *o });
        }
    }
    for (_, o) in m.planos.iter().filter(|(n, _)| !m.drf.iter().any(|r| paralelo(r.normal, *n))) {
        c.a_conferir.push(Pendencia { motivo: INCLINADA, ponto: *o });
    }
    for (r, o) in &m.filetes {
        let texto = format!("R{}", fmt(*r));
        if !pmi.iter().any(|p| p.text.split_whitespace().any(|t| t == texto)) {
            c.a_conferir.push(Pendencia { motivo: REDONDA, ponto: *o });
        }
    }
    c.a_conferir.extend(m.redondas.iter().map(|p| Pendencia { motivo: REDONDA, ponto: *p }));
    c.a_conferir.extend(m.livres.iter().map(|p| Pendencia { motivo: LIVRE, ponto: *p }));
    c
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Bloco de 100 × 60 × 20 com um furo Ø8 no eixo Z em (15, 15).
    fn bloco() -> Medidas {
        let r = |letra, normal, ponto| PlanoRef { letra, ponto, normal, area: 1. };
        Medidas {
            drf: vec![r('A', [0., 0., -1.], [50., 30., 0.]), r('B', [0., -1., 0.], [50., 0., 10.]), r('C', [-1., 0., 0.], [0., 30., 10.])],
            planos: vec![([0., 0., -1.], [50., 30., 0.]), ([0., 0., 1.], [50., 30., 20.]), ([0., -1., 0.], [50., 0., 10.]), ([0., 1., 0.], [50., 60., 10.]), ([-1., 0., 0.], [0., 30., 10.]), ([1., 0., 0.], [100., 30., 10.])],
            furos: vec![GrupoFuros { diametro: 8., eixo: [0., 0., -1.], bocas: vec![[15., 15., 20.]], cego: None, rebaixo: None, escareado: None, classe: String::new() }],
            tol: 1e-4,
            ..Default::default()
        }
    }

    fn cota(nome: &str, a: V3, b: V3) -> Pmi {
        nova(nome.into(), PmiKind::Linear, vec![a, b], [0.; 3], vec![None, None])
    }

    fn completas() -> Vec<Pmi> {
        vec![
            cota("alto", [50., 30., 0.], [50., 30., 20.]),
            cota("largo", [50., 0., 10.], [50., 60., 10.]),
            cota("longo", [0., 30., 10.], [100., 30., 10.]),
            cota("furo x", [0., 15., 20.], [15., 15., 20.]),
            // cotado pela outra face: 60 − 45 = 15, vale igual
            cota("furo y", [15., 60., 20.], [15., 15., 20.]),
            nova("Ø8".into(), PmiKind::Diameter, vec![[15., 15., 20.], [19., 15., 20.]], [0.; 3], vec![None, None]),
        ]
    }

    #[test]
    fn cadeia_aberta_e_completa_determina_a_peca() {
        let c = conferir_medidas(&bloco(), &completas());
        assert_eq!(c, Conferencia::default());
        assert!(c.determina());
    }

    #[test]
    fn cota_a_menos_falta_e_cota_a_mais_sobra() {
        let mut v = completas();
        let x = v.remove(3);
        let c = conferir_medidas(&bloco(), &v);
        assert_eq!(c.faltam, [Pendencia { motivo: FURO, ponto: [15., 15., 20.] }]);
        v.push(x);
        // furo até a direita: 100 − 15 = 85 já sai das outras duas
        v.push(cota("repetida", [15., 15., 20.], [100., 15., 20.]));
        let c = conferir_medidas(&bloco(), &v);
        assert!(c.faltam.is_empty());
        assert_eq!(c.sobram, ["repetida"]);
    }

    #[test]
    fn sem_diametro_ou_com_face_solta_nao_determina() {
        let mut v = completas();
        v.pop();
        assert_eq!(conferir_medidas(&bloco(), &v).faltam[0].motivo, DIAMETRO);
        let mut m = bloco();
        m.redondas.push([1., 2., 3.]);
        let c = conferir_medidas(&m, &completas());
        assert!(c.faltam.is_empty() && !c.determina());
    }

    #[test]
    fn a_chamada_do_rebaixo_dispensa_a_cota_do_degrau() {
        let mut m = bloco();
        m.furos[0].rebaixo = Some((14., 5.));
        // o anel do rebaixo fica em z = 20 − 5 = 15
        m.planos.push(([0., 0., 1.], [20., 15., 15.]));
        assert!(conferir_medidas(&m, &completas()).determina());
        m.furos[0].rebaixo = None;
        assert_eq!(conferir_medidas(&m, &completas()).faltam.len(), 1);
    }
}
