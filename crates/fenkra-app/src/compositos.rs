// SPDX-License-Identifier: LGPL-2.1-or-later
//! Bancada Compósitos (B622): do laminado guardado na peça à entrada do cálculo, sem interface.
//!
//! O molde é a malha das faces e superfícies escolhidas, com a normal exata do kernel em cada vértice. As
//! faces vêm pela referência estável (ADR 0010), então as camadas acompanham a peça quando ela muda.

use crate::i18n::tr;
use fenkra_core::estudo::FaceEstudo;
use fenkra_core::laminado::{CamadaLam, ContornoLam, EixoZero, FamiliaLam, LaminadoDoc, MaterialLam, SimetriaLam};
use fenkra_core::*;
use fenkra_kernel::{Mesh, Topology};
use fenkra_laminado::{material, molde, zonas::Camada, Contorno, Entrada, Familia, Material, Molde, Simetria};
use fenkra_solidos::{refs, RecomputeResult};
use std::hash::{Hash, Hasher};

pub fn para_o_calculo(m: &MaterialLam) -> Material {
    let [xt, xc, yt, yc, s12] = m.resistencia;
    Material {
        nome: m.nome.clone(),
        familia: match m.familia {
            FamiliaLam::Unidirecional => Familia::Unidirecional,
            FamiliaLam::Tecido => Familia::Tecido,
            FamiliaLam::Nucleo => Familia::Nucleo,
        },
        e1: m.e1,
        e2: m.e2,
        g12: m.g12,
        nu12: m.nu12,
        espessura: m.espessura,
        densidade: m.densidade,
        xt,
        xc,
        yt,
        yc,
        s12,
        cis_aviso: m.cisalhamento[0],
        cis_limite: m.cisalhamento[1],
        exemplo: m.exemplo,
    }
}

/// Material de fábrica, com o nome no idioma da pessoa: daí em diante ele é dela.
pub fn de_fabrica(i: usize) -> MaterialLam {
    let m = material::de_fabrica(i);
    MaterialLam {
        nome: tr(&m.nome).into(),
        familia: match m.familia {
            Familia::Unidirecional => FamiliaLam::Unidirecional,
            Familia::Tecido => FamiliaLam::Tecido,
            Familia::Nucleo => FamiliaLam::Nucleo,
        },
        e1: m.e1,
        e2: m.e2,
        g12: m.g12,
        nu12: m.nu12,
        espessura: m.espessura,
        densidade: m.densidade,
        resistencia: [m.xt, m.xc, m.yt, m.yc, m.s12],
        cisalhamento: [m.cis_aviso, m.cis_limite],
        exemplo: m.exemplo,
    }
}

pub fn simetria(s: SimetriaLam) -> Simetria {
    match s {
        SimetriaLam::Nenhuma => Simetria::Nenhuma,
        SimetriaLam::Espelhada => Simetria::Espelhada,
        SimetriaLam::MeioUnico => Simetria::MeioUnico,
    }
}

/// Laminado de partida: [0/45/−45/90] espelhado, o quase isotrópico de sempre.
pub fn novo(molde: Vec<SurfRef>) -> LaminadoDoc {
    let m = de_fabrica(0);
    let camadas = [0., 45., -45., 90.].iter().enumerate().map(|(i, a)| CamadaLam { nome: format!("{} {}", tr("Camada"), i + 1), material: m.nome.clone(), angulo: *a, contorno: ContornoLam::Inteiro, ativa: true });
    LaminadoDoc { molde, camadas: camadas.collect(), materiais: vec![m], ..Default::default() }
}

/// O que impede a conta, antes dela.
#[derive(Clone, Debug, PartialEq)]
pub enum Falta {
    SemMolde,
    /// a superfície (pelo lugar na lista) não existe mais
    SuperficiePerdida(usize),
    SemCamadas,
    /// camada, pelo nome
    EsbocoPerdido(String),
    EsbocoAberto(String),
    MaterialPerdido(String),
}

pub fn texto_da_falta(f: &Falta) -> String {
    let com = |n: &str, t: &str| format!("{n}: {}", tr(t));
    match f {
        Falta::SemMolde => tr("Clique no 3D a superfície do molde: é nela que a primeira camada encosta.").into(),
        Falta::SuperficiePerdida(i) => format!("{} {}. {}", tr("Não achei mais a superfície"), i + 1, tr("Tire da lista e escolha de novo.")),
        Falta::SemCamadas => tr("Acrescente ao menos uma camada ligada.").into(),
        Falta::EsbocoPerdido(n) => com(n, "o sketch do contorno não existe mais ou não tem curvas. Escolha outro."),
        Falta::EsbocoAberto(n) => com(n, "o contorno do sketch não fecha. Feche as curvas ou marque as sobras como construção."),
        Falta::MaterialPerdido(n) => com(n, "o material não está mais na lista. Escolha outro."),
    }
}

/// O pedido de cálculo, já solto da peça: pode ir para outro fio.
#[derive(Clone, Default)]
pub struct Bruto {
    pub pos: Vec<[f64; 3]>,
    pub nrm: Vec<[f64; 3]>,
    pub tris: Vec<[u32; 3]>,
    pub inverter: bool,
    /// tudo menos o molde
    pub entrada: Entrada,
    /// posição de cada camada do cálculo em `LaminadoDoc::camadas` (as desligadas ficam fora)
    pub quais: Vec<usize>,
    pub chave: u64,
}

impl Bruto {
    pub fn entrada(mut self) -> Option<Entrada> {
        self.entrada.molde = Molde::novo(&self.pos, &self.nrm, &self.tris, self.inverter)?;
        Some(self.entrada)
    }
}

/// Malha e, se for uma só, a face que a referência aponta.
fn resolver<'a>(r: &'a RecomputeResult, s: &SurfRef) -> Option<(&'a Mesh, Option<usize>)> {
    match s {
        SurfRef::Plane(_) => None,
        SurfRef::Ref(id) => r.surfaces.iter().find(|x| x.id == *id).map(|x| (&x.mesh, None)),
        SurfRef::Face { point, owner, key, .. } => {
            let dono = key.as_ref().map(|k| k.owner).or(*owner);
            if let Some(x) = r.surfaces.iter().find(|x| Some(x.id) == dono) {
                let m = &x.mesh;
                let f = match key {
                    Some(k) => {
                        let topo = Topology { faces: m.face_info.clone(), edge_mids: vec![], edge_faces: vec![] };
                        let (donos, papeis) = (vec![x.id; topo.faces.len()], refs::surface_roles(topo.faces.len()));
                        refs::find_face(&refs::View { topo: &topo, owners: &donos, roles: &papeis }, k, Some(*point)).ok()?
                    }
                    None => crate::simulacao::face_no_ponto(m, *point)?,
                };
                return Some((m, Some(f)));
            }
            let f = FaceEstudo { ponto: *point, chave: *key };
            r.bodies.iter().find_map(|b| Some((&b.mesh, Some(crate::simulacao::achar_face(b, &f)?))))
        }
    }
}

/// Laços fechados das curvas de um sketch, sem as de construção, no plano dele.
fn contorno(r: &RecomputeResult, id: Id) -> Result<Contorno, bool> {
    let s = r.sketches.iter().find(|s| s.feature == id).ok_or(false)?;
    let seg: Vec<[[f64; 3]; 2]> = s.ents.iter().filter(|e| !e.1).flat_map(|e| e.2.windows(2)).map(|w| [w[0].map(f64::from), w[1].map(f64::from)]).collect();
    if seg.is_empty() {
        return Err(false);
    }
    let maior = seg.iter().flatten().flatten().fold(1f64, |m, v| m.max(v.abs()));
    let mut c = Contorno { origem: s.frame.origin, x: s.frame.x, y: s.frame.y(), lacos: vec![] };
    for l in molde::encadear(&seg, 1e-5 * maior) {
        if !molde::fechada(&l) {
            return Err(true);
        }
        let v = l[1..].iter().map(|p| c.no_plano(*p)).collect();
        c.lacos.push(v);
    }
    Ok(c)
}

/// Junta o molde, os contornos e as camadas. Devolve tudo o que falta, não só a primeira coisa.
pub fn montar(r: &RecomputeResult, l: &LaminadoDoc) -> Result<Bruto, Vec<Falta>> {
    let (mut faltas, mut b) = (vec![], Bruto { inverter: l.inverter, ..Default::default() });
    if l.molde.is_empty() {
        faltas.push(Falta::SemMolde);
    }
    for (i, s) in l.molde.iter().enumerate() {
        let Some((m, face)) = resolver(r, s) else {
            faltas.push(Falta::SuperficiePerdida(i));
            continue;
        };
        let base = b.pos.len() as u32;
        let n = m.positions.len() as u32 / 3;
        b.pos.extend((0..n).map(|k| crate::simulacao::ponto(m, k)));
        b.nrm.extend((0..n as usize).map(|k| std::array::from_fn(|j| m.normals.get(3 * k + j).copied().unwrap_or(0.) as f64)));
        let quais = face.map_or(0..m.indices.len(), |f| crate::simulacao::faixa(m, f));
        b.tris.extend(m.indices[quais].chunks_exact(3).map(|t| [base + t[0], base + t[1], base + t[2]]));
    }
    let e = &mut b.entrada;
    (e.eixo, e.giro, e.semente, e.passo, e.simetria) = (l.eixo.vetor(), l.giro, l.semente, l.passo, simetria(l.simetria));
    e.materiais = l.materiais.iter().map(para_o_calculo).collect();
    let mut esbocos: Vec<Id> = vec![];
    for (i, c) in l.camadas.iter().enumerate().filter(|(_, c)| c.ativa) {
        let material = l.materiais.iter().position(|m| m.nome == c.material);
        if material.is_none() {
            faltas.push(Falta::MaterialPerdido(c.nome.clone()));
        }
        let contorno = match c.contorno {
            ContornoLam::Inteiro => None,
            ContornoLam::Esboco(id) => match esbocos.iter().position(|x| *x == id) {
                Some(k) => Some(k),
                None => match contorno(r, id) {
                    Ok(x) => {
                        esbocos.push(id);
                        e.contornos.push(x);
                        Some(esbocos.len() - 1)
                    }
                    Err(aberto) => {
                        faltas.push(if aberto { Falta::EsbocoAberto(c.nome.clone()) } else { Falta::EsbocoPerdido(c.nome.clone()) });
                        None
                    }
                },
            },
        };
        e.camadas.push(Camada { nome: c.nome.clone(), material: material.unwrap_or(0), angulo: c.angulo, contorno });
        b.quais.push(i);
    }
    if b.quais.is_empty() {
        faltas.push(Falta::SemCamadas);
    }
    if !faltas.is_empty() {
        return Err(faltas);
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for v in b.pos.iter().chain(&b.nrm).flatten() {
        v.to_bits().hash(&mut h);
    }
    b.tris.hash(&mut h);
    b.inverter.hash(&mut h);
    format!("{:?}", (&b.entrada, &b.quais)).hash(&mut h);
    b.chave = h.finish();
    Ok(b)
}

/// Espessura das camadas que cobrem o molde inteiro: é o que o engrosso sabe fazer.
pub fn espessura_inteira(e: &Entrada, pilha: &[fenkra_laminado::Item]) -> f64 {
    pilha.iter().map(|p| &e.camadas[p.base]).filter(|c| c.contorno.is_none()).map(|c| e.materiais[c.material].espessura).sum()
}

/// Número para um campo de expressão da peça.
fn expressao(v: f64) -> String {
    let t = format!("{v:.4}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Cria o engrosso das camadas inteiras ou acerta a espessura do que já foi criado.
pub fn gerar_solido(d: &mut Document, espessura: f64) -> Option<Id> {
    let l = d.laminado.clone()?;
    let (cheio, zero) = (expressao(espessura), "0".to_string());
    let (t1, t2) = if l.inverter { (zero, cheio) } else { (cheio, zero) };
    let velho = l.solido.and_then(|id| d.features.iter_mut().find(|f| f.id == id));
    if let Some(FeatureKind::ThickSurface(t)) = velho.map(|f| &mut f.kind) {
        (t.t1, t.t2) = (t1, t2);
        return l.solido;
    }
    let [s] = l.molde[..] else { return None };
    let id = d.add_feature(FeatureKind::ThickSurface(ThickSurface::normal(s, &t1, &t2)));
    if let Some(f) = d.features.iter_mut().find(|f| f.id == id) {
        f.name = tr("Laminado").into();
    }
    if let Some(l) = &mut d.laminado {
        l.solido = Some(id);
    }
    Some(id)
}

/// Espessura gravada no engrosso do laminado, se ele ainda existe.
pub fn espessura_do_solido(d: &Document) -> Option<f64> {
    let id = d.laminado.as_ref()?.solido?;
    match &d.feature(id)?.kind {
        FeatureKind::ThickSurface(t) => [&t.t1, &t.t2].iter().map(|x| x.parse::<f64>().ok()).sum(),
        _ => None,
    }
}

/// Nome da peça de exemplo da bancada.
pub const EXEMPLO: &str = "Painel curvo";

/// Painel de cilindro, raio 300 mm, 60° de abertura e 400 mm de comprimento, com o sketch do reforço
/// (120 × 150 mm) num plano acima dele. O laminado já vem montado.
pub fn painel_curvo() -> Document {
    let mut d = Document::new(EXEMPLO);
    let mut n = 9_700_000u64;
    let mut al = || {
        n += 1;
        Id(n)
    };
    let s = |x: &str| x.to_string();
    let (r, sen, cos) = (300., 150., 300. * (30f64).to_radians().cos());
    let mut arco = SketchData::default();
    let (c, a, b) = (arco.add_point(&mut al, 0., 0.), arco.add_point(&mut al, sen, cos), arco.add_point(&mut al, -sen, cos));
    let curva = arco.add_curve(&mut al, sketch::Curve::Arc { c, s: a, e: b }, false);
    debug_assert!((sen.hypot(cos) - r).abs() < 1e-9);
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::YZ), data: arco }));
    let molde = d.add_geometry(RefKind::SurfExtrude { curve: CurveRef::SketchCurve { sketch: sk, curve: curva }, dir: AxisRef::Origin(OriginAxis::X), length: s("400"), length2: s("0"), until: None, until2: None, mais: vec![] });
    let plano = d.add_geometry(RefKind::OffsetPlane { base: PlaneRef::Origin(OriginPlane::XY), offset: s("340") });
    let mut ret = SketchData::default();
    let p = [[140., -75.], [260., -75.], [260., 75.], [140., 75.]].map(|p| ret.add_point(&mut al, p[0], p[1]));
    for i in 0..4 {
        ret.add_curve(&mut al, sketch::Curve::Line { a: p[i], b: p[(i + 1) % 4] }, false);
    }
    let reforco = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Datum(plano), data: ret }));
    if let Some(f) = d.features.iter_mut().find(|f| f.id == reforco) {
        f.name = tr("Contorno do reforço").into();
    }
    if let Some(x) = d.references.iter_mut().find(|x| x.id == plano) {
        x.visible = false;
    }
    let mut l = novo(vec![SurfRef::Ref(molde)]);
    l.camadas.push(CamadaLam { nome: tr("Reforço local").into(), material: l.materiais[0].nome.clone(), angulo: 0., contorno: ContornoLam::Esboco(reforco), ativa: true });
    l.eixo = EixoZero::X;
    // para fora do arco, que é o lado que se vê ao abrir
    l.inverter = true;
    d.laminado = Some(l);
    d
}

/// O exemplo da tela inicial: o painel curvo com o sólido das oito camadas inteiras, 8 × 0,188 mm.
pub fn exemplo() -> Document {
    let mut d = painel_curvo();
    let uma = d.laminado.as_ref().and_then(|l| l.materiais.first()).map_or(0., |m| m.espessura);
    gerar_solido(&mut d, 8. * uma);
    d
}

/// Painel em barril, curvo nas duas direções: o arco de raio 520 gira 60° em torno de X. Nele a fibra
/// precisa girar para assentar. Serve à demonstração do mapa de cisalhamento e aos testes.
pub fn painel_de_dupla_curva() -> Document {
    let mut d = Document::new("Painel de dupla curvatura");
    let mut n = 9_720_000u64;
    let mut al = || {
        n += 1;
        Id(n)
    };
    let mut arco = SketchData::default();
    let (c, a, b) = (arco.add_point(&mut al, 200., -220.), arco.add_point(&mut al, 400., 260.), arco.add_point(&mut al, 0., 260.));
    let curva = arco.add_curve(&mut al, sketch::Curve::Arc { c, s: a, e: b }, false);
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XZ), data: arco }));
    let molde = d.add_geometry(RefKind::SurfRevolve { curve: CurveRef::SketchCurve { sketch: sk, curve: curva }, axis: AxisRef::Origin(OriginAxis::X), angle: "30".into(), angle2: "30".into(), mais: vec![] });
    d.laminado = Some(LaminadoDoc { inverter: true, ..novo(vec![SurfRef::Ref(molde)]) });
    d
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::f64::consts::PI;

    /// O exemplo, da peça ao número. À mão: arco de 300·π/3 = 314,159 por 400 = 125663,71 mm²; reforço
    /// 120 × 2·300·asen(75/300) = 120 × 151,608 = 18192,97 mm². São 8 camadas de 0,188 mm no painel (1,504 mm)
    /// e 10 no reforço (1,88 mm). Massa: (125663,71·1,504 + 18192,97·0,376)·1,58/1000 = 309,43 g.
    #[test]
    fn exemplo_tem_a_espessura_e_a_massa_da_conta() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let d = painel_curvo();
        let r = fenkra_solidos::recompute(&d);
        assert!(r.status.values().all(|s| !matches!(s, fenkra_solidos::Status::Error(_))), "{:?}", r.status);
        let b = montar(&r, d.laminado.as_ref().unwrap()).unwrap_or_else(|f| panic!("{f:?}"));
        assert_eq!(b.quais, [0, 1, 2, 3, 4]);
        let e = b.entrada().unwrap();
        let x = e.calcular(&|| false).unwrap();
        assert!((x.area / (400. * 100. * PI) - 1.).abs() < 2e-4, "{}", x.area);
        assert_eq!(x.zonas.len(), 2);
        assert!((x.zonas[0].espessura - 1.504).abs() < 1e-9 && (x.zonas[1].espessura - 1.88).abs() < 1e-9);
        assert!((x.zonas[1].area / 18_192.97 - 1.).abs() < 1e-3, "{}", x.zonas[1].area);
        assert!((x.massa / 309.43 - 1.).abs() < 1e-3, "{}", x.massa);
        for c in &x.camadas {
            assert!(c.cisalhamento < 0.5 && c.plano.is_ok(), "{} {:?}", c.cisalhamento, c.plano.as_ref().err());
            assert!((c.area_plana / c.area - 1.).abs() < 2e-3);
        }
        assert!((espessura_inteira(&e, &x.pilha) - 1.504).abs() < 1e-9);
    }

    /// B137: a superfície muda e as camadas vão junto. Raio e comprimento novos no mesmo sketch: 450 mm de
    /// comprimento no lugar de 400 leva a área a 141371,67 mm², sem mexer no laminado.
    #[test]
    fn camadas_acompanham_a_superficie_que_muda() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let mut d = painel_curvo();
        let antes = montar(&fenkra_solidos::recompute(&d), d.laminado.as_ref().unwrap()).ok().unwrap().chave;
        for r in &mut d.references {
            if let RefKind::SurfExtrude { length, .. } = &mut r.kind {
                *length = "450".into();
            }
        }
        let b = montar(&fenkra_solidos::recompute(&d), d.laminado.as_ref().unwrap()).ok().unwrap();
        assert_ne!(b.chave, antes);
        let x = b.entrada().unwrap().calcular(&|| false).unwrap();
        assert!((x.area / 141_371.67 - 1.).abs() < 2e-4, "{}", x.area);
        assert!(x.camadas.iter().all(|c| c.plano.is_ok()));
    }

    /// O exemplo abre com o sólido em dia: a mesma espessura que o laminado dá.
    #[test]
    fn exemplo_ja_vem_com_o_solido() {
        let d = exemplo();
        assert!((espessura_do_solido(&d).unwrap() - 1.504).abs() < 1e-9);
        if fenkra_kernel::AVAILABLE {
            assert_eq!(fenkra_solidos::recompute(&d).bodies.len(), 1);
        }
    }

    /// Dupla curvatura não abre sem girar a fibra. Área à mão, por Pappus: a superfície do arco de raio 520 com
    /// centro a −220 do eixo, de −θ a θ com sen θ = 200/520, girado 60°: (π/3)·520·(2·520·sen θ − 220·2θ).
    #[test]
    fn dupla_curvatura_gira_a_fibra() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let d = painel_de_dupla_curva();
        let x = montar(&fenkra_solidos::recompute(&d), d.laminado.as_ref().unwrap()).unwrap_or_else(|f| panic!("{f:?}")).entrada().unwrap().calcular(&|| false).unwrap();
        let t = (200f64 / 520.).asin();
        let conta = PI / 3. * 520. * (2. * 200. - 440. * t);
        assert!((x.area / conta - 1.).abs() < 5e-4, "{} contra {conta}", x.area);
        for c in &x.camadas {
            assert!(c.cisalhamento > 1. && c.plano.is_ok(), "{} {:?}", c.cisalhamento, c.plano.as_ref().err());
        }
    }

    /// Engrosso de 1,504 mm para fora: setor de coroa, (301,504² − 300²)·(π/6)·400 = 189473,64 mm³. Mudar a
    /// espessura acerta o mesmo comando, e inverter passa para o outro lado.
    #[test]
    fn solido_do_laminado_tem_o_volume_da_conta_e_se_atualiza() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let coroa = |a: f64, b: f64| (b * b - a * a) * PI / 6. * 400.;
        let mut d = painel_curvo();
        // de que lado a normal do molde está decide se o laminado cresce para fora
        let e = montar(&fenkra_solidos::recompute(&d), d.laminado.as_ref().unwrap()).ok().unwrap().entrada().unwrap();
        let fora = |e: &Entrada| {
            let n = e.molde.normal(0, e.molde.cantos(0)[0]);
            let p = e.molde.cantos(0)[0];
            n[1] * p[1] + n[2] * p[2] > 0.
        };
        let certo = |f: bool, t: f64| if f { coroa(300., 300. + t) } else { coroa(300. - t, 300.) };
        let volume = |d: &Document| {
            let r = fenkra_solidos::recompute(d);
            assert_eq!(r.bodies.len(), 1, "{:?}", r.status);
            r.bodies[0].mass.volume
        };
        let id = gerar_solido(&mut d, 1.504).unwrap();
        assert!((volume(&d) / certo(fora(&e), 1.504) - 1.).abs() < 1e-5, "{}", volume(&d));
        assert_eq!(espessura_do_solido(&d), Some(1.504));
        let n = d.features.len();
        assert_eq!(gerar_solido(&mut d, 3.), Some(id));
        assert_eq!(d.features.len(), n);
        assert!((volume(&d) / certo(fora(&e), 3.) - 1.).abs() < 1e-5);
        d.laminado.as_mut().unwrap().inverter = false;
        gerar_solido(&mut d, 3.);
        assert!((volume(&d) / certo(!fora(&e), 3.) - 1.).abs() < 1e-5);
    }

    /// O molde pode ser uma face de um sólido: o tampo do bloco 80 × 50 dá 4000 mm².
    #[test]
    fn face_de_solido_serve_de_molde_e_faltas_dizem_o_que_fazer() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let mut d = Document::new("b");
        let mut n = 100u64;
        let mut al = || {
            n += 1;
            Id(n)
        };
        let mut data = SketchData::default();
        data.add_rect(&mut al, [0., 0.], [80., 50.], false);
        let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
        d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind("20".into()), reverse: false, taper: "0".into(), thin: None, thin_side: 0, dir: None, ends: Default::default() }));
        let r = fenkra_solidos::recompute(&d);
        let b = &r.bodies[0];
        let topo = (0..b.mesh.face_ranges.len()).find(|f| {
            let faixa = crate::simulacao::faixa(&b.mesh, *f);
            b.mesh.indices[faixa].iter().all(|i| (crate::simulacao::ponto(&b.mesh, *i)[2] - 20.).abs() < 1e-3)
        });
        let key = b.face_key(topo.unwrap());
        let face = SurfRef::Face { point: [40., 25., 20.], normal: [0., 0., 1.], owner: None, key };
        let mut l = novo(vec![face]);
        let x = montar(&r, &l).ok().unwrap().entrada().unwrap().calcular(&|| false).unwrap();
        assert!((x.area - 4000.).abs() < 1e-3, "{}", x.area);

        l.molde = vec![SurfRef::Ref(Id(4242))];
        l.camadas[0].contorno = ContornoLam::Esboco(Id(4243));
        l.camadas[1].material = "outro".into();
        let f = montar(&r, &l).err().unwrap();
        assert_eq!(f, [Falta::SuperficiePerdida(0), Falta::EsbocoPerdido(l.camadas[0].nome.clone()), Falta::MaterialPerdido(l.camadas[1].nome.clone())]);
        l = novo(vec![]);
        l.camadas.iter_mut().for_each(|c| c.ativa = false);
        assert_eq!(montar(&r, &l).err().unwrap(), [Falta::SemMolde, Falta::SemCamadas]);
    }
}
