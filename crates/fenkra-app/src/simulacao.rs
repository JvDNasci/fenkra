// SPDX-License-Identifier: LGPL-2.1-or-later
//! Bancada Simulação (B159): do estudo guardado na peça ao modelo de cálculo, sem interface.
//!
//! Resolve as faces pela referência estável, monta o `fenkra_simulacao::Modelo`, diz o que falta e
//! calcula a identidade do modelo, que decide se um resultado ainda vale.

use crate::i18n::tr;
use fenkra_core::estudo::{Condicao, DirecaoCarga, Estudo, FaceEstudo, TamanhoElemento, TipoCondicao};
use fenkra_core::Document;
use fenkra_kernel::Topology;
use fenkra_simulacao::medidas::{tamanho_automatico, Medidas};
use fenkra_simulacao::{Carga, MalhaFechada, Material, Modelo, Problema, G};
use fenkra_solidos::{refs, BodyResult, RecomputeResult};

/// O corpo que o estudo analisa: o escolhido ou, se há um só, ele.
pub fn corpo<'a>(e: &Estudo, r: &'a RecomputeResult) -> Option<(usize, &'a BodyResult)> {
    match e.corpo {
        Some(id) => r.bodies.iter().enumerate().find(|(_, b)| b.collector == id),
        None => r.bodies.first().filter(|_| r.bodies.len() == 1).map(|b| (0, b)),
    }
}

/// Quadrado da distância de `p` ao triângulo `t`.
fn dist2(p: [f64; 3], t: [[f64; 3]; 3]) -> f64 {
    let s = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let d = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (u, v, w) = (s(t[1], t[0]), s(t[2], t[0]), s(p, t[0]));
    let (uu, uv, vv, wu, wv) = (d(u, u), d(u, v), d(v, v), d(w, u), d(w, v));
    let det = uu * vv - uv * uv;
    if det > 1e-14 * uu * vv {
        let (a, b) = ((vv * wu - uv * wv) / det, (uu * wv - uv * wu) / det);
        if a >= 0. && b >= 0. && a + b <= 1. {
            let q = [w[0] - a * u[0] - b * v[0], w[1] - a * u[1] - b * v[1], w[2] - a * u[2] - b * v[2]];
            return d(q, q);
        }
    }
    // fora do triângulo (ou triângulo sem área): o lado mais perto
    [(0, 1), (1, 2), (2, 0)].into_iter().fold(f64::MAX, |m, (i, j)| {
        let (l, x) = (s(t[j], t[i]), s(p, t[i]));
        let k = (d(l, x) / d(l, l).max(1e-300)).clamp(0., 1.);
        let q = [x[0] - k * l[0], x[1] - k * l[1], x[2] - k * l[2]];
        m.min(d(q, q))
    })
}

/// Triângulos (posição em `indices`) da face `f`.
pub fn faixa(m: &fenkra_kernel::Mesh, f: usize) -> std::ops::Range<usize> {
    let ini = m.face_ranges.get(f).map_or(m.indices.len(), |x| *x as usize);
    let fim = m.face_ranges.get(f + 1).map_or(m.indices.len(), |x| *x as usize);
    ini..fim.max(ini)
}

pub fn ponto(m: &fenkra_kernel::Mesh, i: u32) -> [f64; 3] {
    let k = i as usize * 3;
    [m.positions[k] as f64, m.positions[k + 1] as f64, m.positions[k + 2] as f64]
}

/// Acha a face da condição no corpo de agora. Com chave, vale a chave (ADR 0010): se ela não resolve, a
/// face está perdida, e nenhuma outra entra no lugar. Sem chave (corpo importado, papel desconhecido),
/// vale a face que ainda passa pelo ponto clicado.
pub fn achar_face(b: &BodyResult, f: &FaceEstudo) -> Option<usize> {
    if let Some(k) = &f.chave {
        let topo = Topology { faces: b.mesh.face_info.clone(), edge_mids: vec![], edge_faces: vec![] };
        return refs::find_face(&refs::View { topo: &topo, owners: &b.face_owner, roles: &b.face_role }, k, Some(f.ponto)).ok();
    }
    face_no_ponto(&b.mesh, f.ponto)
}

/// Face da malha que passa pelo ponto, a menos de 0,05 mm.
pub fn face_no_ponto(m: &fenkra_kernel::Mesh, p: [f64; 3]) -> Option<usize> {
    let (mut melhor, mut d) = (None, 0.05f64 * 0.05);
    for j in 0..m.face_ranges.len() {
        for t in m.indices[faixa(m, j)].chunks_exact(3) {
            let x = dist2(p, [ponto(m, t[0]), ponto(m, t[1]), ponto(m, t[2])]);
            if x < d {
                (melhor, d) = (Some(j), x);
            }
        }
    }
    melhor
}

pub fn malha(b: &BodyResult) -> MalhaFechada {
    let m = &b.mesh;
    let mut s = MalhaFechada { pos: (0..m.positions.len() as u32 / 3).map(|i| ponto(m, i)).collect(), ..Default::default() };
    for f in 0..m.face_ranges.len() {
        for t in m.indices[faixa(m, f)].chunks_exact(3) {
            s.tri.push([t[0], t[1], t[2]]);
            s.face.push(f as u32);
        }
    }
    s
}

/// Material do estudo: o digitado ou o da tabela, com a condição a que o escoamento se refere.
pub fn material(doc: &Document, e: &Estudo, b: &BodyResult) -> (String, Material, &'static str) {
    let nome = fenkra_core::materiais::material_do_corpo(doc, b.collector);
    let densidade = fenkra_core::materiais::densidade(&nome);
    if let Some(p) = &e.material {
        return (nome, Material { e: (p.e > 0.).then_some(p.e), nu: p.nu, escoamento: (p.escoamento > 0.).then_some(p.escoamento), densidade }, "");
    }
    match fenkra_simulacao::mecanica(&nome) {
        Some(m) => (nome, Material { e: m.e, nu: m.nu, escoamento: m.escoamento, densidade }, m.condicao),
        None => (nome, Material { densidade, nu: 0.3, ..Default::default() }, ""),
    }
}

/// Sentido da carga, unitário. `Normal` empurra contra a face; `None` quando a média das normais se
/// anula (um furo inteiro, por exemplo).
fn direcao(d: DirecaoCarga, inverter: bool, malha: &MalhaFechada, faces: &[u32]) -> Option<[f64; 3]> {
    let s = if inverter { -1. } else { 1. };
    match d {
        DirecaoCarga::X => Some([s, 0., 0.]),
        DirecaoCarga::Y => Some([0., s, 0.]),
        DirecaoCarga::Z => Some([0., 0., s]),
        DirecaoCarga::Normal => {
            let n = malha.normal(faces);
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            (l > 0.05).then(|| n.map(|x| -s * x / l))
        }
    }
}

/// O que impede de calcular: o que o crate aponta e o que só a peça sabe.
#[derive(Clone, Debug, PartialEq)]
pub enum Falta {
    /// a peça não tem corpo sólido
    SemCorpo,
    /// há mais de um corpo e nenhum foi escolhido (ou o escolhido sumiu)
    EscolherCorpo,
    /// "contra a face" se anula nas faces da condição
    SemDirecao(String),
    Modelo(Problema),
}

/// Texto do que falta, já dizendo o que fazer.
pub fn texto_da_falta(f: &Falta) -> String {
    let com = |nome: &str, t: &str| format!("{nome}: {}", tr(t));
    match f {
        Falta::SemCorpo => tr("A peça ainda não tem corpo sólido. Modele ou importe um corpo primeiro.").into(),
        Falta::EscolherCorpo => tr("A peça tem mais de um corpo: escolha qual analisar.").into(),
        Falta::SemDirecao(n) => com(n, "contra a face se anula aqui (a face dá a volta inteira, como um furo). Escolha X, Y ou Z."),
        Falta::Modelo(p) => match p {
            Problema::SemFixacao => tr("Falta prender a peça: use Fixar e clique nas faces que não se movem.").into(),
            Problema::SemCarga => tr("Falta o que força a peça: use Força, Pressão ou Peso próprio.").into(),
            Problema::SemE => tr("O material não tem módulo de elasticidade. Ligue Digitar valores e informe E.").into(),
            Problema::PoissonInvalido => tr("O coeficiente de Poisson deve ficar entre 0 e 0,49.").into(),
            Problema::SemEscoamento => tr("O material não tem tensão de escoamento definida. Ligue Digitar valores e informe o limite.").into(),
            Problema::SemDensidade => tr("O material não tem densidade, e o peso próprio precisa dela.").into(),
            Problema::FacePerdida(n) => com(n, "uma face não existe mais na peça. Tire o item em vermelho e escolha a face de novo."),
            Problema::SemFaces(n) => com(n, "clique ao menos uma face no 3D."),
            Problema::CargaSoNaFixa => tr("A carga está só em faces fixas: ela vai direto para o apoio e a peça não sente nada.").into(),
            Problema::CargaNula => tr("Todas as cargas valem zero.").into(),
        },
    }
}

/// O estudo resolvido na peça de agora.
pub struct Montado {
    pub corpo: usize,
    pub modelo: Modelo,
    /// faces que só encostam na base (B160)
    pub encostos: Vec<u32>,
    /// face resolvida de cada item de cada condição (`None` = perdida)
    pub faces: Vec<Vec<Option<usize>>>,
    pub faltas: Vec<Falta>,
}

/// Monta o modelo (com `tamanho` zero: quem mede a peça decide) e junta o que falta.
pub fn montar(doc: &Document, e: &Estudo, r: &RecomputeResult) -> Result<Montado, Falta> {
    if r.bodies.is_empty() {
        return Err(Falta::SemCorpo);
    }
    let (ib, b) = corpo(e, r).ok_or(Falta::EscolherCorpo)?;
    let malha = malha(b);
    let mut faltas = vec![];
    let mut faces = vec![];
    let (mut fixas, mut cargas, mut encostos) = (vec![], vec![], vec![]);
    let mut incompleta = [false; 2];
    for c in &e.condicoes {
        let achadas: Vec<Option<usize>> = c.faces.iter().map(|f| achar_face(b, f)).collect();
        let mut boas: Vec<u32> = achadas.iter().flatten().map(|j| *j as u32).collect();
        boas.sort_unstable();
        boas.dedup();
        let usa_faces = !matches!(c.tipo, TipoCondicao::Peso { .. });
        let ruim = if usa_faces && achadas.iter().any(Option::is_none) {
            Some(Problema::FacePerdida(c.nome.clone()))
        } else {
            (usa_faces && boas.is_empty()).then(|| Problema::SemFaces(c.nome.clone()))
        };
        faces.push(achadas);
        if let Some(p) = ruim {
            faltas.push(Falta::Modelo(p));
            incompleta[usize::from(c.tipo != TipoCondicao::Fixacao)] = true;
            continue;
        }
        match c.tipo {
            TipoCondicao::Fixacao if c.so_encosta => encostos.extend(boas),
            TipoCondicao::Fixacao => fixas.extend(boas),
            TipoCondicao::Pressao { valor } => cargas.push(Carga::Pressao { faces: boas, valor: if c.inverter { -valor } else { valor } }),
            TipoCondicao::Forca { valor, direcao: d } => match direcao(d, c.inverter, &malha, &boas) {
                Some(n) => cargas.push(Carga::Forca { faces: boas, vetor: n.map(|x| x * valor) }),
                None => {
                    faltas.push(Falta::SemDirecao(c.nome.clone()));
                    incompleta[1] = true;
                }
            },
            TipoCondicao::Peso { g, direcao: d } => {
                let n = direcao(if d == DirecaoCarga::Normal { DirecaoCarga::Z } else { d }, c.inverter, &malha, &[]).unwrap_or([0., 0., -1.]);
                cargas.push(Carga::Volume { aceleracao: n.map(|x| x * g * G) });
            }
        }
    }
    fixas.sort_unstable();
    fixas.dedup();
    encostos.sort_unstable();
    encostos.dedup();
    // presa de todo vale mais que encostada
    encostos.retain(|f| !fixas.contains(f));
    let modelo = Modelo { malha, material: material(doc, e, b).1, fixas, cargas, tamanho: 0. };
    // uma condição incompleta já foi apontada pelo nome: não repetir como "falta prender"
    for p in fenkra_simulacao::verificar(&modelo) {
        let repetida = (p == Problema::SemFixacao && incompleta[0]) || (p == Problema::SemCarga && incompleta[1]);
        if !repetida {
            faltas.push(Falta::Modelo(p));
        }
    }
    Ok(Montado { corpo: ib, modelo, encostos, faces, faltas })
}

/// Lado do elemento, em mm.
pub fn tamanho(t: TamanhoElemento, d: &Medidas) -> f64 {
    match t {
        TamanhoElemento::Grosso => tamanho_automatico(d, 1_500.),
        TamanhoElemento::Medio => tamanho_automatico(d, 5_000.),
        TamanhoElemento::Fino => tamanho_automatico(d, 14_000.),
        TamanhoElemento::Valor(h) => h.max(1e-3),
    }
}

/// Hash FNV-1a de 64 bits sobre números arredondados a sete algarismos: refazer a mesma peça dá a mesma
/// identidade, e qualquer mudança de medida dá outra.
struct Fnv(u64);
impl Fnv {
    fn bytes(&mut self, b: &[u8]) {
        for x in b {
            self.0 = (self.0 ^ *x as u64).wrapping_mul(0x0100_0000_01b3);
        }
    }
    fn num(&mut self, v: f64) {
        self.bytes(if v.abs() < 1e-7 { "0".into() } else { format!("{v:.6e}") }.as_bytes());
        self.bytes(b";");
    }
}

/// Identidade da geometria do corpo, pelas medidas exatas do B-rep (não pela malha de exibição).
pub fn hash_do_corpo(b: &BodyResult) -> u64 {
    let mut h = Fnv(0xcbf2_9ce4_8422_2325);
    h.num(b.mass.volume);
    h.num(b.mass.area);
    b.mass.center.iter().for_each(|v| h.num(*v));
    for (i, f) in b.mesh.face_info.iter().enumerate() {
        h.bytes(&[f.kind]);
        h.bytes(&b.face_role.get(i).copied().unwrap_or(-1).to_le_bytes());
        h.num(f.area);
        f.dir.iter().chain(&f.point).for_each(|v| h.num(*v));
    }
    h.0
}

/// Identidade de tudo o que muda a resposta, menos o tamanho do elemento: geometria, material, faces e
/// cargas. Nome de condição não entra.
pub fn hash_do_modelo(b: &BodyResult, m: &Modelo) -> u64 {
    let mut h = Fnv(hash_do_corpo(b));
    for v in [m.material.e.unwrap_or(0.), m.material.nu, m.material.escoamento.unwrap_or(0.), m.material.densidade] {
        h.num(v);
    }
    h.bytes(format!("{:?}", m.fixas).as_bytes());
    for c in &m.cargas {
        let (faces, v): (&[u32], Vec<f64>) = match c {
            Carga::Forca { faces, vetor } => (faces, vetor.to_vec()),
            Carga::Pressao { faces, valor } => (faces, vec![*valor]),
            Carga::Volume { aceleracao } => (&[], aceleracao.to_vec()),
        };
        h.bytes(format!("{faces:?}").as_bytes());
        v.iter().for_each(|x| h.num(*x));
    }
    h.0
}

/// Junta à identidade do modelo as faces que só encostam; sem nenhuma, a identidade não muda.
pub fn com_encostos(hash: u64, encostos: &[u32]) -> u64 {
    if encostos.is_empty() {
        return hash;
    }
    let mut h = Fnv(hash);
    h.bytes(format!("encosto{encostos:?}").as_bytes());
    h.0
}

/// Nome novo para uma condição: "Força 2".
pub fn nome_livre(e: &Estudo, base: &str) -> String {
    (1..).map(|k| format!("{base} {k}")).find(|n| !e.condicoes.iter().any(|c| &c.nome == n)).unwrap_or_default()
}

/// Condição nova com os valores de partida.
pub fn nova(e: &Estudo, tipo: TipoCondicao, faces: Vec<FaceEstudo>) -> Condicao {
    let base = match tipo {
        TipoCondicao::Fixacao => "Fixação",
        TipoCondicao::Forca { .. } => "Força",
        TipoCondicao::Pressao { .. } => "Pressão",
        TipoCondicao::Peso { .. } => "Peso",
    };
    Condicao { nome: nome_livre(e, tr(base)), tipo, inverter: matches!(tipo, TipoCondicao::Peso { .. }), faces, so_encosta: false }
}

/// Pontos espalhados na face `f`, com a normal, para os símbolos do 3D. A sequência é fixa: o símbolo
/// não pula de lugar entre um quadro e outro.
pub fn amostras(b: &BodyResult, f: usize, n: usize) -> Vec<([f64; 3], [f64; 3])> {
    let m = &b.mesh;
    let tris: Vec<([[f64; 3]; 3], [f64; 3], f64)> = m.indices[faixa(m, f)]
        .chunks_exact(3)
        .map(|t| {
            let p = [ponto(m, t[0]), ponto(m, t[1]), ponto(m, t[2])];
            let (u, v) = ([0, 1, 2].map(|k| p[1][k] - p[0][k]), [0, 1, 2].map(|k| p[2][k] - p[0][k]));
            let c = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let l = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt();
            (p, c.map(|x| x / l.max(1e-300)), l / 2.)
        })
        .collect();
    let total: f64 = tris.iter().map(|t| t.2).sum();
    if total <= 0. {
        return vec![];
    }
    (0..n)
        .map(|k| {
            let fr = |a: f64| (0.5 + a * k as f64).fract();
            let mut alvo = (k as f64 + 0.5) / n as f64 * total;
            let t = tris.iter().find(|t| {
                alvo -= t.2;
                alvo <= 0.
            });
            let (p, nrm, _) = t.or(tris.last()).expect("há triângulo");
            let (mut a, mut b) = (fr(0.754_877_666), fr(0.569_840_291));
            if a + b > 1. {
                (a, b) = (1. - a, 1. - b);
            }
            ([0, 1, 2].map(|i| p[0][i] + a * (p[1][i] - p[0][i]) + b * (p[2][i] - p[0][i])), *nrm)
        })
        .collect()
}

/// Nome da peça de exemplo da bancada.
pub const EXEMPLO: &str = "Suporte engastado";

/// Peça de exemplo da bancada: uma mão-francesa engastada na parede com 500 N na ponta. Devolve o
/// documento sem as condições; `estudo_de_exemplo` as põe pelas faces da peça calculada.
pub fn suporte() -> Document {
    use fenkra_core::*;
    let s = |x: &str| x.to_string();
    let mut d = Document::new(EXEMPLO);
    d.props.material = "Aço 1020".into();
    let mut data = SketchData::default();
    let mut n = 9_700_000u64;
    let mut al = || {
        n += 1;
        Id(n)
    };
    // perfil em L no plano XZ: encosto na parede (x = 0), braço de 120 mm e canto de dentro com raio 10
    let p = [[0., 0.], [12., 0.], [12., 38.], [22., 48.], [120., 48.], [120., 60.], [0., 60.]].map(|p| data.add_point(&mut al, p[0], p[1]));
    let centro = data.add_point(&mut al, 22., 38.);
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        // o arco é anti-horário: vai da ponta de cima à de baixo
        let c = if i == 2 { sketch::Curve::Arc { c: centro, s: b, e: a } } else { sketch::Curve::Line { a, b } };
        data.add_curve(&mut al, c, false);
    }
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XZ), data }));
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind(s("40")), reverse: false, taper: s("0"), thin: None, thin_side: 0, dir: None, ends: Default::default() }));
    d
}

/// Estudo do exemplo: prende a face da parede e empurra a da ponta para baixo.
pub fn estudo_de_exemplo(b: &BodyResult) -> Estudo {
    let face = |quer: [f64; 3]| {
        let i = b.mesh.face_info.iter().enumerate().filter(|(_, f)| f.kind == 0).max_by(|(_, x), (_, y)| {
            let v = |f: &fenkra_kernel::FaceInfo| (0..3).map(|k| f.dir[k] * quer[k]).sum::<f64>() * 1e6 + (0..3).map(|k| f.point[k] * quer[k]).sum::<f64>();
            v(x).total_cmp(&v(y))
        });
        i.map(|(j, f)| FaceEstudo { ponto: f.point, chave: b.face_key(j) }).into_iter().collect::<Vec<_>>()
    };
    let mut e = Estudo { nome: format!("{} 1", tr("Estudo")), corpo: Some(b.collector), ..Default::default() };
    let c = nova(&e, TipoCondicao::Fixacao, face([-1., 0., 0.]));
    e.condicoes.push(c);
    let mut f = nova(&e, TipoCondicao::Forca { valor: 500., direcao: DirecaoCarga::Z }, face([1., 0., 0.]));
    f.inverter = true;
    e.condicoes.push(f);
    e
}

#[cfg(test)]
mod testes {
    use super::*;
    use fenkra_core::{Extent, FeatureKind};

    fn calc(d: &Document) -> RecomputeResult {
        fenkra_solidos::recompute(d)
    }

    #[test]
    fn material_da_tabela_existe_para_todo_nome_do_fenkra() {
        for m in fenkra_core::materiais::MATERIAIS.iter() {
            assert!(fenkra_simulacao::mecanica(m.nome).is_some(), "{} sem propriedades mecânicas", m.nome);
        }
    }

    /// Mão-francesa de 40 mm de largura, braço de 12 mm, 500 N na ponta.
    /// Conta à mão: o apoio devolve os 500 N, e a flecha fica acima da de uma viga engastada no fim do
    /// raio, P L³/(3 E I) com L = 98 e I = 40·12³/12 = 5760 mm⁴, porque o encosto e o canto também cedem.
    /// Volume: (12·60 + 108·12 + (1 − π/4)·10²)·40.
    #[test]
    fn exemplo_calcula_e_o_apoio_devolve_a_forca() {
        if !fenkra_kernel::AVAILABLE {
            return; // sem o OpenCASCADE não há sólido para conferir
        }
        let mut d = suporte();
        let r = calc(&d);
        assert_eq!(r.bodies.len(), 1);
        assert!((r.bodies[0].mass.volume - (12. * 60. + 108. * 12. + (1. - std::f64::consts::FRAC_PI_4) * 100.) * 40.).abs() < 1e-3, "{}", r.bodies[0].mass.volume);
        d.estudos.push(estudo_de_exemplo(&r.bodies[0]));
        let mut m = montar(&d, &d.estudos[0], &r).ok().unwrap();
        assert!(m.faltas.is_empty(), "{:?}", m.faltas);
        m.modelo.tamanho = 8.;
        use fenkra_simulacao::Resolvedor;
        let res = fenkra_simulacao::Interno.resolver(&m.modelo, &Default::default()).unwrap();
        assert!((res.reacao_total[2] - 500.).abs() < 0.5, "{:?}", res.reacao_total);
        let e = m.modelo.material.e.unwrap();
        let viga = 500. * 98f64.powi(3) / (3. * e * 5760.);
        assert!(res.desloc_max > viga && res.desloc_max < 2.5 * viga, "{} contra {viga}", res.desloc_max);
    }

    /// Mudar a altura do braço mantém as faces presas às mesmas faces e troca a identidade; refazer sem
    /// mudar nada mantém a identidade; tirar a peça de baixo da condição vira face perdida, com o nome.
    #[test]
    fn faces_sobrevivem_a_edicao_e_o_hash_acusa_a_mudanca() {
        if !fenkra_kernel::AVAILABLE {
            return; // sem o OpenCASCADE não há sólido para conferir
        }
        let mut d = suporte();
        let r = calc(&d);
        d.estudos.push(estudo_de_exemplo(&r.bodies[0]));
        let a = montar(&d, &d.estudos[0], &r).ok().unwrap();
        let ha = hash_do_modelo(&r.bodies[0], &a.modelo);
        let r2 = calc(&d);
        assert_eq!(ha, hash_do_modelo(&r2.bodies[0], &montar(&d, &d.estudos[0], &r2).ok().unwrap().modelo));
        // largura de 40 para 55
        let ext = d.features.iter().position(|f| matches!(f.kind, FeatureKind::Extrude(_))).unwrap();
        if let FeatureKind::Extrude(x) = &mut d.features[ext].kind {
            x.extent = Extent::Blind("55".into());
        }
        let r3 = calc(&d);
        let c = montar(&d, &d.estudos[0], &r3).ok().unwrap();
        assert!(c.faltas.is_empty(), "{:?}", c.faltas);
        assert_ne!(ha, hash_do_modelo(&r3.bodies[0], &c.modelo));
        let f = c.faces[0][0].unwrap();
        assert!((r3.bodies[0].mesh.face_info[f].area - 60. * 55.).abs() < 1e-6);
        // chave de um comando que não existe mais
        let mut e = d.estudos[0].clone();
        e.condicoes[0].faces[0].chave.as_mut().unwrap().owner = fenkra_core::Id(123_456);
        let m = montar(&d, &e, &r3).ok().unwrap();
        assert_eq!(m.faltas, vec![Falta::Modelo(Problema::FacePerdida(e.condicoes[0].nome.clone()))]);
    }

    /// B160: a face que só encosta sai das fixas, muda a identidade e não basta para prender a peça.
    #[test]
    fn encosto_nao_conta_como_fixacao() {
        if !fenkra_kernel::AVAILABLE {
            return; // sem o OpenCASCADE não há sólido para conferir
        }
        let d = suporte();
        let r = calc(&d);
        let mut e = estudo_de_exemplo(&r.bodies[0]);
        let a = montar(&d, &e, &r).ok().unwrap();
        assert_eq!((a.modelo.fixas.len(), a.encostos.len()), (1, 0));
        e.condicoes[0].so_encosta = true;
        let b = montar(&d, &e, &r).ok().unwrap();
        assert_eq!((b.modelo.fixas.len(), &b.encostos), (0, &a.modelo.fixas));
        assert!(b.faltas.contains(&Falta::Modelo(Problema::SemFixacao)), "{:?}", b.faltas);
        assert_eq!(com_encostos(7, &[]), 7);
        assert_ne!(com_encostos(7, &[1]), com_encostos(7, &[2]));
    }

    #[test]
    fn verificador_fala_uma_vez_de_cada_falta() {
        if !fenkra_kernel::AVAILABLE {
            return; // sem o OpenCASCADE não há sólido para conferir
        }
        let d = suporte();
        let r = calc(&d);
        let mut e = Estudo::default();
        let v = |e: &Estudo| montar(&d, e, &r).ok().unwrap().faltas;
        assert_eq!(v(&e), vec![Falta::Modelo(Problema::SemFixacao), Falta::Modelo(Problema::SemCarga)]);
        e.condicoes.push(nova(&e, TipoCondicao::Fixacao, vec![]));
        assert_eq!(v(&e), vec![Falta::Modelo(Problema::SemFaces(e.condicoes[0].nome.clone())), Falta::Modelo(Problema::SemCarga)]);
        for f in [Falta::SemCorpo, Falta::EscolherCorpo, Falta::SemDirecao("Força 1".into())] {
            assert!(!texto_da_falta(&f).is_empty());
        }
    }

    /// Sem chave, a face é a que passa pelo ponto; longe de tudo, está perdida.
    #[test]
    fn face_sem_chave_vai_pelo_ponto() {
        if !fenkra_kernel::AVAILABLE {
            return; // sem o OpenCASCADE não há sólido para conferir
        }
        let r = calc(&suporte());
        let b = &r.bodies[0];
        for (j, _) in b.mesh.face_info.iter().enumerate() {
            let (p, _) = amostras(b, j, 5)[2];
            assert_eq!(achar_face(b, &FaceEstudo { ponto: p, chave: None }), Some(j));
        }
        assert_eq!(achar_face(b, &FaceEstudo { ponto: [500., 0., 0.], chave: None }), None);
    }
}
