// SPDX-License-Identifier: LGPL-2.1-or-later
//! B127: rota de tubo dobrado por pontos.
//!
//! Como funciona: a rota são os pontos do eixo (ponta, cruzamentos das retas e ponta) e um raio de
//! centro por cruzamento. No documento ela não é um tipo novo: vira uma polilinha de referência e um
//! membro estrutural de tubo redondo com os cantos em dobra de dobradeira, cada canto com o raio dele.
//! Assim o sólido, a lista de corte, a tabela de dobras e o desenho são os que o tubo dobrado já tem
//! (`st_dobra_geo`, `st_dobra_maquina`), e o modelo é a única fonte: esta janela lê a rota do membro
//! toda vez.
//!
//! A volta da tabela para os pontos (`refazer_pontos`) é a conferência: quem dobra a barra só com o
//! avanço, o giro e o ângulo tem de chegar aos mesmos pontos.

use crate::geo3d::{self, V3};
use crate::st_dobra_maquina::{de_xyz, para_xyz, RotaTubo, RotaXyz};
use fenkra_core::expr::eval_str;
use fenkra_core::{BendMode, CornerMode, CurveRef, Document, FeatureKind, Id, PointRef, RefKind, SectionKind, StructJoint, StructMember, TubeBend};

/// Menor dobra que o membro separa em duas pernas (abaixo disso a guia é lida como curva suave).
pub const ANGULO_MINIMO: f64 = 5.;

/// Uma rota como a pessoa a digita.
#[derive(Clone, Debug, PartialEq)]
pub struct ParamRota {
    pub nome: String,
    /// ponta, cruzamentos das retas e ponta
    pub pontos: Vec<V3>,
    /// raio de centro de cada cruzamento (`pontos.len() - 2`)
    pub raios: Vec<f64>,
    pub diametro: f64,
    pub parede: f64,
    /// menor raio da ferramenta (0 = sem aviso)
    pub raio_min: f64,
    /// menor trecho reto da máquina (0 = sem aviso)
    pub reto_min: f64,
    /// vazio = o material da peça
    pub material: String,
}

impl Default for ParamRota {
    fn default() -> Self {
        ParamRota {
            nome: "Rota".into(),
            pontos: vec![[0., 0., 0.], [300., 0., 0.], [300., 200., 0.], [300., 200., 250.]],
            raios: vec![50., 50.],
            diametro: 25.,
            parede: 2.,
            raio_min: 0.,
            reto_min: 0.,
            material: String::new(),
        }
    }
}

impl ParamRota {
    /// A tabela da dobradeira: retos, e para cada dobra giro, ângulo, raio e arco. Erra com o motivo
    /// quando a rota não dá para dobrar.
    pub fn tabela(&self) -> Result<RotaTubo, String> {
        if self.pontos.len() < 2 {
            return Err("a rota precisa de ao menos dois pontos".into());
        }
        if self.pontos.iter().flatten().chain(&self.raios).any(|v| !v.is_finite()) {
            return Err("há coordenada ou raio que não é número".into());
        }
        if !(self.diametro > 0. && self.parede > 0. && 2. * self.parede < self.diametro) {
            return Err(format!("tubo de {} x {}: a parede precisa ser maior que zero e menor que metade do diâmetro", self.diametro, self.parede));
        }
        if self.raio_min < 0. || self.reto_min < 0. {
            return Err("os mínimos da ferramenta não podem ser negativos".into());
        }
        if self.raios.len() + 2 != self.pontos.len() {
            return Err(format!("{} pontos pedem {} raios, mas vieram {}", self.pontos.len(), self.pontos.len() - 2, self.raios.len()));
        }
        for (k, w) in self.pontos.windows(3).enumerate() {
            let (Some(a), Some(b)) = (geo3d::unit(geo3d::sub(w[1], w[0])), geo3d::unit(geo3d::sub(w[2], w[1]))) else {
                return Err(format!("dois pontos vizinhos coincidem perto do ponto {}", k + 2));
            };
            let ang = geo3d::dot(a, b).clamp(-1., 1.).acos().to_degrees();
            if ang <= ANGULO_MINIMO {
                return Err(format!("o ponto {} dobra só {ang:.2}°: apague-o ou passe de {ANGULO_MINIMO}°", k + 2));
            }
            if self.raios[k] <= self.diametro / 2. {
                return Err(format!("o raio do ponto {} precisa ser maior que metade do diâmetro ({:.2} mm)", k + 2, self.diametro / 2.));
            }
        }
        if self.pontos.windows(2).any(|w| geo3d::dist(w[0], w[1]) < 1e-6) {
            return Err("dois pontos vizinhos coincidem".into());
        }
        de_xyz(&RotaXyz { pontos: self.pontos.clone(), raios: self.raios.clone() })
    }

    /// Avisos pelos mínimos digitados. Sem valor digitado não há aviso: o programa não traz tabela.
    pub fn avisos(&self) -> Vec<String> {
        let Ok(t) = self.tabela() else { return vec![] };
        let mut out = vec![];
        for (k, d) in t.dobras.iter().enumerate() {
            if d.raio < self.raio_min - 1e-9 {
                out.push(format!("dobra {}: raio de {:.1} mm abaixo do mínimo digitado de {:.1} mm", k + 1, d.raio, self.raio_min));
            }
        }
        for (k, l) in t.retos.iter().enumerate() {
            if *l < self.reto_min - 1e-9 {
                out.push(format!("trecho reto {}: {l:.1} mm abaixo do mínimo digitado de {:.1} mm", k + 1, self.reto_min));
            }
        }
        out
    }

    /// Maior distância entre os pontos digitados e os refeitos só com a tabela.
    pub fn erro_da_volta(&self) -> Result<f64, String> {
        let volta = refazer_pontos(&self.tabela()?, &self.pontos)?;
        Ok(volta.iter().zip(&self.pontos).map(|(a, b)| geo3d::dist(*a, *b)).fold(0., f64::max))
    }

    /// Eixo do tubo com os arcos, em pontos (para desenhar): cada arco em passos de até 10°.
    pub fn eixo(&self) -> Result<Vec<V3>, String> {
        eixo_com_arcos(&self.pontos, &self.raios)
    }

    fn designacao(&self) -> String {
        format!("{}x{}", num(self.diametro), num(self.parede))
    }
}

/// Número curto para gravar em campo de expressão.
pub(crate) fn num(v: f64) -> String {
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// Eixo de uma rota com os cantos arredondados (também a do feixe do chicote).
pub fn eixo_com_arcos(pontos: &[V3], raios: &[f64]) -> Result<Vec<V3>, String> {
    let (Some(p0), Some(pn)) = (pontos.first(), pontos.last()) else { return Err("a rota está sem pontos".into()) };
    let mut out = vec![*p0];
    for (k, w) in pontos.windows(3).enumerate() {
        let r = raios.get(k).copied().unwrap_or(0.);
        let (Some(a), Some(b)) = (geo3d::unit(geo3d::sub(w[1], w[0])), geo3d::unit(geo3d::sub(w[2], w[1]))) else {
            return Err(format!("dois pontos vizinhos coincidem perto do ponto {}", k + 2));
        };
        let c = geo3d::dot(a, b).clamp(-1., 1.);
        let ang = c.acos();
        let Some(lado) = geo3d::unit(geo3d::sub(b, geo3d::mul(a, c))).filter(|_| r > 0. && ang > 1e-9) else {
            out.push(w[1]);
            continue;
        };
        let t = r * (ang / 2.).tan();
        let ini = geo3d::sub(w[1], geo3d::mul(a, t));
        let n = ((ang.to_degrees() / 10.).ceil() as usize).max(2);
        for i in 0..=n {
            let f = ang * i as f64 / n as f64;
            out.push(geo3d::add(ini, geo3d::add(geo3d::mul(a, r * f.sin()), geo3d::mul(lado, r * (1. - f.cos())))));
        }
    }
    out.push(*pn);
    Ok(out)
}

/// Refaz os pontos do eixo a partir da tabela (avanço, giro, ângulo, raio), sem olhar os pontos do
/// meio: `modelo` só diz onde a barra começa, para onde ela aponta e para que lado vai a primeira dobra,
/// que são os três dados que a tabela não carrega.
pub fn refazer_pontos(tabela: &RotaTubo, modelo: &[V3]) -> Result<Vec<V3>, String> {
    let [p0, p1, ..] = modelo else { return Err("a rota precisa de ao menos dois pontos".into()) };
    let u = geo3d::unit(geo3d::sub(*p1, *p0)).ok_or("os dois primeiros pontos coincidem")?;
    let lado = modelo.get(2).and_then(|p2| {
        let v = geo3d::sub(*p2, *p1);
        geo3d::unit(geo3d::sub(v, geo3d::mul(u, geo3d::dot(v, u))))
    });
    let v = lado.unwrap_or_else(|| geo3d::any_perp(u));
    let w = geo3d::cross(u, v);
    let xyz = para_xyz(tabela)?;
    Ok(xyz.pontos.iter().map(|q| geo3d::add(*p0, geo3d::add(geo3d::mul(u, q[0]), geo3d::add(geo3d::mul(v, q[1]), geo3d::mul(w, q[2]))))).collect())
}

fn dobra(p: &ParamRota, raio: f64) -> TubeBend {
    let opcional = |v: f64| if v > 0. { num(v) } else { String::new() };
    TubeBend { mode: BendMode::Dobradeira, radius: num(raio), min_radius: opcional(p.raio_min), min_straight: opcional(p.reto_min), ..Default::default() }
}

/// Juntas da rota: o canto `k` fica entre as pernas `k` e `k + 1`.
fn juntas(p: &ParamRota, id: Id) -> Vec<StructJoint> {
    p.raios
        .iter()
        .enumerate()
        .map(|(k, r)| StructJoint { mine: k + 1, other: id, other_path: k, mode: CornerMode::Dobra, first: false, gap: None, bend: Some(dobra(p, *r)), fit: None })
        .collect()
}

fn polilinha(p: &ParamRota) -> RefKind {
    RefKind::Polyline { points: p.pontos.iter().map(|q| PointRef::Fixed(*q)).collect(), closed: false }
}

/// Cria a rota no documento: a polilinha guia e o tubo.
pub fn criar(doc: &mut Document, p: &ParamRota) -> Result<Id, String> {
    p.tabela()?;
    let guia = doc.add_geometry(polilinha(p));
    let id = doc.add_feature(FeatureKind::StructMember(StructMember {
        paths: vec![CurveRef::Ref(guia)],
        family: "Tubo redondo".into(),
        designation: p.designacao(),
        kind: SectionKind::TuboRedondo,
        dims: vec![num(p.diametro), num(p.parede)],
        anchor: 0,
        angle: "0".into(),
        off_x: "0".into(),
        off_y: "0".into(),
        ext1: "0".into(),
        ext2: "0".into(),
        corner: CornerMode::Nenhum,
        gap: "0".into(),
        joints: vec![],
        material: p.material.clone(),
        mirror: false,
        tube_bend: Some(dobra(p, p.raios.first().copied().unwrap_or(p.diametro * 2.))),
        fit: Default::default(),
    }));
    if let Some(f) = doc.feature_mut(id) {
        if !p.nome.trim().is_empty() {
            f.name = p.nome.trim().into();
        }
        if let FeatureKind::StructMember(m) = &mut f.kind {
            m.joints = juntas(p, id);
        }
    }
    Ok(id)
}

/// Lê a rota de um membro. `None` quando o membro não é uma rota por pontos: outra seção, guia que
/// não é uma polilinha de pontos digitados, canto que não é dobra de dobradeira.
pub fn ler(doc: &Document, id: Id) -> Option<ParamRota> {
    let f = doc.feature(id)?;
    let FeatureKind::StructMember(m) = &f.kind else { return None };
    let ([CurveRef::Ref(guia)], SectionKind::TuboRedondo, Some(tb)) = (m.paths.as_slice(), m.kind, m.tube_bend.as_ref()) else { return None };
    if tb.mode != BendMode::Dobradeira || m.anchor != 0 {
        return None;
    }
    let RefKind::Polyline { points, closed: false } = &doc.references.iter().find(|r| r.id == *guia)?.kind else { return None };
    let pontos: Vec<V3> = points.iter().map(|p| if let PointRef::Fixed(q) = p { Some(*q) } else { None }).collect::<Option<_>>()?;
    let vars = doc.eval_params().ok()?;
    let val = |t: &str| eval_str(t, &vars).ok();
    // ponta prolongada muda o comprimento sem mudar os pontos: a tabela da janela mentiria
    if val(&m.ext1)? != 0. || val(&m.ext2)? != 0. {
        return None;
    }
    let (diametro, parede) = (val(m.dims.first()?)?, val(m.dims.get(1)?)?);
    let mut raios = vec![];
    for k in 0..pontos.len().saturating_sub(2) {
        let par = |j: &&StructJoint| j.other == id && ((j.mine == k + 1 && j.other_path == k) || (j.mine == k && j.other_path == k + 1));
        let b = match m.joints.iter().find(par) {
            Some(j) => j.bend.as_ref().filter(|b| b.mode == BendMode::Dobradeira && j.mode == CornerMode::Dobra)?,
            None => tb,
        };
        raios.push(if b.radius.trim().is_empty() { crate::st_dobra::raio_minimo_automatico(m.kind, &[diametro, parede]) } else { val(&b.radius)? });
    }
    let minimo = |t: &str| if t.trim().is_empty() { Some(0.) } else { val(t) };
    Some(ParamRota { nome: f.name.clone(), pontos, raios, diametro, parede, raio_min: minimo(&tb.min_radius)?, reto_min: minimo(&tb.min_straight)?, material: m.material.clone() })
}

/// Rotas por pontos do documento, na ordem dos comandos.
pub fn rotas(doc: &Document) -> Vec<(Id, ParamRota)> {
    doc.active_features().filter_map(|(_, f)| ler(doc, f.id).map(|p| (f.id, p))).collect()
}

/// Leva as mudanças para uma rota que já existe. Medida que não mudou continua como estava escrita, para
/// não trocar uma expressão pelo valor dela.
pub fn atualizar(doc: &mut Document, id: Id, p: &ParamRota) -> Result<(), String> {
    p.tabela()?;
    let antes = ler(doc, id).ok_or("este tubo não é uma rota por pontos")?;
    let Some(FeatureKind::StructMember(m)) = doc.feature(id).map(|f| &f.kind) else { return Err("a rota não existe mais".into()) };
    let Some(CurveRef::Ref(guia)) = m.paths.first().cloned() else { return Err("a rota perdeu a guia".into()) };
    if antes.pontos != p.pontos {
        let r = doc.references.iter_mut().find(|r| r.id == guia).ok_or("a rota perdeu a guia")?;
        r.kind = polilinha(p);
    }
    let Some(f) = doc.feature_mut(id) else { return Err("a rota não existe mais".into()) };
    if !p.nome.trim().is_empty() {
        f.name = p.nome.trim().into();
    }
    let FeatureKind::StructMember(m) = &mut f.kind else { return Err("a rota não existe mais".into()) };
    if antes.diametro != p.diametro || antes.parede != p.parede {
        for (k, (a, b)) in [(antes.diametro, p.diametro), (antes.parede, p.parede)].into_iter().enumerate() {
            if a != b {
                m.dims[k] = num(b);
            }
        }
        m.family = "Tubo redondo".into();
        m.designation = p.designacao();
    }
    m.material = p.material.clone();
    if antes.raios != p.raios || antes.raio_min != p.raio_min || antes.reto_min != p.reto_min {
        m.joints.retain(|j| j.other != id);
        m.joints.extend(juntas(p, id));
        if let Some(tb) = m.tube_bend.as_mut() {
            let novo = dobra(p, 0.);
            tb.min_radius = novo.min_radius;
            tb.min_straight = novo.min_straight;
        }
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    /// Rota padrão: 300 em X, 200 em Y e 250 em Z, dois cantos de 90° com raio 50 (tangente 50).
    /// Retos: 300 − 50 = 250; 200 − 50 − 50 = 100; 250 − 50 = 200. Arcos: 50·π/2 = 78,5398.
    /// Giro da segunda dobra: a primeira fechou para +Y e deixou o "lado" em −X; a segunda abre para +Z,
    /// um quarto de volta pela mão direita em torno de +Y: 90°. Desenvolvido: 550 + 157,0796 = 707,0796.
    #[test]
    fn tabela_bate_com_a_conta_a_mao() {
        let t = ParamRota::default().tabela().unwrap();
        for (l, e) in t.retos.iter().zip([250., 100., 200.]) {
            assert!((l - e).abs() < 1e-9, "{:?}", t.retos);
        }
        assert_eq!(t.dobras.len(), 2);
        assert!((t.dobras[0].rotacao).abs() < 1e-9 && (t.dobras[1].rotacao - 90.).abs() < 1e-9);
        assert!(t.dobras.iter().all(|d| (d.angulo - 90.).abs() < 1e-9 && (d.arco - 50. * FRAC_PI_2).abs() < 1e-9));
        assert!((t.desenvolvido() - 707.079_632_679).abs() < 1e-6);
    }

    #[test]
    fn a_tabela_refaz_os_pontos_em_rota_torta() {
        // quatro cantos fora de esquadro, com raios diferentes e a barra começando fora da origem
        let p = ParamRota {
            pontos: vec![[10., -20., 5.], [240., 30., 60.], [310., 260., -40.], [90., 380., 120.], [130., 600., 300.], [-150., 640., 280.]],
            raios: vec![40., 55., 60., 45.],
            ..Default::default()
        };
        assert!(p.erro_da_volta().unwrap() < 1e-6);
        // a conferência enxerga um erro: 1° a mais no giro da segunda dobra desloca a ponta
        let mut t = p.tabela().unwrap();
        t.dobras[1].rotacao += 1.;
        let q = refazer_pontos(&t, &p.pontos).unwrap();
        assert!(geo3d::dist(*q.last().unwrap(), *p.pontos.last().unwrap()) > 1.);
    }

    #[test]
    fn avisos_so_com_os_valores_digitados() {
        let mut p = ParamRota::default();
        assert!(p.avisos().is_empty());
        p.raio_min = 60.;
        p.reto_min = 120.;
        // dois raios de 50 e só o trecho do meio (100) abaixo de 120
        let a = p.avisos();
        assert_eq!(a.len(), 3, "{a:?}");
        assert!(a[2].starts_with("trecho reto 2"), "{a:?}");
    }

    #[test]
    fn entrada_errada_diz_o_que_corrigir() {
        let base = ParamRota::default;
        assert!(ParamRota { raios: vec![50.], ..base() }.tabela().unwrap_err().contains("pedem 2 raios"));
        assert!(ParamRota { raios: vec![150., 150.], ..base() }.tabela().unwrap_err().contains("reduza o raio"));
        assert!(ParamRota { raios: vec![10., 50.], ..base() }.tabela().unwrap_err().contains("metade do diâmetro"));
        assert!(ParamRota { parede: 13., ..base() }.tabela().unwrap_err().contains("parede"));
        let reta = ParamRota { pontos: vec![[0.; 3], [100., 0., 0.], [200., 1., 0.]], raios: vec![50.], ..base() };
        assert!(reta.tabela().unwrap_err().contains("apague-o"));
        let mut d = Document::new("t");
        let antes = d.clone();
        assert!(criar(&mut d, &reta).is_err());
        assert_eq!(d, antes, "entrada errada não deixa resto na peça");
    }

    #[test]
    fn eixo_desenhado_tem_o_comprimento_desenvolvido() {
        let p = ParamRota::default();
        let e = p.eixo().unwrap();
        let l: f64 = e.windows(2).map(|w| geo3d::dist(w[0], w[1])).sum();
        // corda de 10° encurta o arco em 1 − sen(5°)/rad(5°) = 0,13 %
        assert!((l - 707.0796).abs() < 0.25, "{l}");
    }
}
