// SPDX-License-Identifier: LGPL-2.1-or-later
//! Verificação dos cordões de solda com os esforços do pórtico (B631).
//!
//! Como funciona:
//! 1. **Quem o cordão une.** Cada trecho tem as direções das duas pernas; um ponto logo abaixo de cada
//!    perna cai dentro da peça daquele lado (barra, chapa ou reforço).
//! 2. **Que ponta de barra passa por ele.** A barra que chega de topo tem a perna do filete correndo
//!    para dentro dela em todo o contorno; na barra que recebe, essas direções se anulam. Todos os
//!    cordões da mesma ponta trabalham juntos. Chapa no caminho (placa de topo, cantoneira) leva o
//!    mesmo esforço para o cordão do outro lado dela.
//! 3. **O esforço.** Corta-se a barra na altura do centro do grupo: força e momento que o resto da
//!    estrutura faz nela, somando a carga distribuída do toco, levados ao centro do grupo.
//! 4. **A divisão.** Método elástico: o cordão é uma linha, e a força por comprimento em `r` é
//!    `q = F/L + θ × r`, com `θ = I⁻¹·M` e `I = ∫(r²·1 − r·rᵀ) ds`. É a forma no espaço da conta de livro
//!    (`F/L`, `M·y/Ix`, `T·r/Ip`): serve para contorno aberto, intermitente e em vários planos, e a soma
//!    do cordão devolve o esforço. Pernas diferentes entram com peso proporcional.
//! 5. **A comparação** com a resistência por comprimento de `st_ligacoes::filete`.
//!
//! O que não tem caminho de carga claro sai como **não verificada**, com o motivo. É
//! pré-dimensionamento: quem aprova é o engenheiro. Unidades: N, mm, MPa.

use crate::geo3d::{self, V3};
use crate::st_no_solido::Malha;
use crate::st_parede_tubo::{self as parede, Banzo, Esforco, Parede, Pe};
use crate::st_portico::{Portico, Resultado};
use crate::st_memoria::aquecer_estrutura;
use crate::{structural_members, weld_beads, MemberSolid, StructItem};
use fenkra_core::{BeadShape, Document, FeatureKind, Id, SectionKind};
use fenkra_kernel::cross;
use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

thread_local! {
    static TEMPOS: RefCell<Vec<(&'static str, f64)>> = const { RefCell::new(Vec::new()) };
}

/// Segundos gastos em cada etapa da última verificação desta thread.
pub fn tempos() -> Vec<(&'static str, f64)> {
    TEMPOS.with(|t| t.borrow().clone())
}

/// Soma à etapa o tempo desde `t` e devolve o novo início.
fn marcar(etapa: &'static str, t: Instant) -> Instant {
    TEMPOS.with(|v| v.borrow_mut().push((etapa, t.elapsed().as_secs_f64())));
    Instant::now()
}

/// Frase que acompanha todo resultado.
pub const AVISO: &str = "pré-dimensionamento: quem aprova é o engenheiro responsável";

/// Eletrodos com a resistência mínima à tração do metal da solda (MPa). Fonte em `procedencia.md`.
pub const ELETRODOS: [(&str, f64); 2] = [("E60XX", 415.), ("E70XX", 485.)];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opcoes {
    /// resistência do metal da solda (MPa)
    pub fw: f64,
    /// escoamento do metal base (MPa)
    pub fy: f64,
}

impl Default for Opcoes {
    fn default() -> Self {
        Opcoes { fw: 485., fy: 250. }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Estado {
    Verificada,
    Reprovada,
    /// o motivo
    NaoVerificada(String),
}

impl Estado {
    pub fn rotulo(&self) -> &'static str {
        match self {
            Estado::Verificada => "verificada",
            Estado::Reprovada => "reprovada",
            Estado::NaoVerificada(_) => "NÃO VERIFICADA",
        }
    }
}

/// O resultado de um cordão: um comando de solda, ou a parte dele que une o mesmo par de peças.
#[derive(Clone, Debug, PartialEq)]
pub struct SoldaVerificada {
    pub feature: Id,
    pub nome: String,
    /// as duas peças unidas
    pub pecas: [String; 2],
    pub perna: f64,
    /// comprimento de fato soldado
    pub comprimento: f64,
    pub estado: Estado,
    /// ponta de barra de onde veio o esforço: (comando, linha, é o fim)
    pub ponta: Option<(Id, usize, bool)>,
    /// centro do grupo de cordões
    pub centro: V3,
    /// força e momento que o grupo transmite à barra, no centro dele (global)
    pub forca: V3,
    pub momento: V3,
    /// nos eixos da barra: normal (tração positiva), cortante, torção e flexão
    pub n: f64,
    pub v: f64,
    pub t: f64,
    pub m: f64,
    pub pior_ponto: V3,
    /// força por comprimento no pior ponto e a resistência (N/mm)
    pub q: f64,
    pub q_rd: f64,
    pub aproveitamento: Option<f64>,
    /// perna que levaria o aproveitamento a 100 %
    pub perna_necessaria: Option<f64>,
    /// espessura da peça mais fina, medida no sólido
    pub espessura: Option<f64>,
    pub conta: String,
    pub avisos: Vec<String>,
    /// linhas do cordão, para a cor no 3D
    pub linhas: Vec<[V3; 2]>,
    /// a parede do tubo onde este cordão pega, quando ele solda numa face de tubo
    pub parede: Option<Parede>,
}

/// Perna mínima do filete de um passe pela espessura da peça mais fina (mm).
pub fn perna_minima(t: f64) -> f64 {
    crate::st_lig_plano::perna_minima(t)
}

/// Perna máxima do filete ao longo da borda de uma peça de espessura `t` (mm).
pub fn perna_maxima(t: f64) -> f64 {
    if t < 6.35 {
        t
    } else {
        t - 1.5
    }
}

/// Trecho reto de cordão com o peso da perna.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Linha {
    pub a: V3,
    pub b: V3,
    pub perna: f64,
}

/// Divisão elástica de um esforço num grupo de linhas de solda.
#[derive(Clone, Copy, Debug)]
pub struct Grupo {
    pub centro: V3,
    /// Σ perna·comprimento
    peso: f64,
    /// F/peso e θ
    fu: V3,
    teta: V3,
}

fn soma(a: V3, b: V3, k: f64) -> V3 {
    geo3d::add(a, geo3d::mul(b, k))
}

/// Autovalores e autovetores de uma matriz simétrica 3×3 (rotações de Jacobi).
fn autos(mut a: [[f64; 3]; 3]) -> ([f64; 3], [V3; 3]) {
    let mut v = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    for _ in 0..60 {
        let (p, q) = [(0, 1), (0, 2), (1, 2)].into_iter().max_by(|x, y| a[x.0][x.1].abs().total_cmp(&a[y.0][y.1].abs())).unwrap();
        if a[p][q].abs() <= 1e-15 * (a[0][0].abs() + a[1][1].abs() + a[2][2].abs()) {
            break;
        }
        let th = 0.5 * (2. * a[p][q]).atan2(a[q][q] - a[p][p]);
        let (s, c) = th.sin_cos();
        for k in 0..3 {
            let (x, y) = (a[k][p], a[k][q]);
            a[k][p] = c * x - s * y;
            a[k][q] = s * x + c * y;
        }
        for k in 0..3 {
            let (x, y) = (a[p][k], a[q][k]);
            a[p][k] = c * x - s * y;
            a[q][k] = s * x + c * y;
        }
        for r in v.iter_mut() {
            let (x, y) = (r[p], r[q]);
            r[p] = c * x - s * y;
            r[q] = s * x + c * y;
        }
    }
    ([a[0][0], a[1][1], a[2][2]], [0, 1, 2].map(|j| [v[0][j], v[1][j], v[2][j]]))
}

/// Centro do grupo (ponderado pela perna).
pub fn centro(linhas: &[Linha]) -> Option<V3> {
    let mut c = [0.; 3];
    let mut p = 0.;
    for l in linhas {
        let w = l.perna * geo3d::dist(l.a, l.b);
        c = soma(c, geo3d::lerp(l.a, l.b, 0.5), w);
        p += w;
    }
    (p > 1e-9).then(|| geo3d::mul(c, 1. / p))
}

/// Divide `f` e `m` (no centro do grupo) pelas linhas. Erro quando o grupo não tem como resistir ao
/// momento: um cordão reto só não segura giro em torno dele mesmo.
pub fn dividir(linhas: &[Linha], f: V3, m: V3) -> Result<Grupo, String> {
    let c = centro(linhas).ok_or("cordão sem comprimento")?;
    let mut s = [[0.; 3]; 3];
    let mut peso = 0.;
    for l in linhas {
        let w = l.perna * geo3d::dist(l.a, l.b);
        let (a, b) = (geo3d::sub(l.a, c), geo3d::sub(l.b, c));
        for i in 0..3 {
            for j in 0..3 {
                s[i][j] += w / 6. * (2. * a[i] * a[j] + 2. * b[i] * b[j] + a[i] * b[j] + b[i] * a[j]);
            }
        }
        peso += w;
    }
    let tr = s[0][0] + s[1][1] + s[2][2];
    let mut ine = [[0.; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            ine[i][j] = if i == j { tr } else { 0. } - s[i][j];
        }
    }
    let (val, vet) = autos(ine);
    let maior = val.iter().fold(0f64, |a, b| a.max(*b));
    let mut teta = [0.; 3];
    for k in 0..3 {
        let mk = geo3d::dot(m, vet[k]);
        if val[k] > 1e-9 * maior && val[k] > 0. {
            teta = soma(teta, vet[k], mk / val[k]);
        } else if mk.abs() > 1e-6 * geo3d::norm(m).max(geo3d::norm(f) * (tr / peso).sqrt()).max(1.) {
            return Err(format!("o cordão é uma reta só e não segura o giro em torno dela ({:.0} N·mm): solde também outro lado", mk.abs()));
        }
    }
    Ok(Grupo { centro: c, peso, fu: geo3d::mul(f, 1. / peso), teta })
}

impl Grupo {
    /// Força por comprimento num ponto do cordão de perna `perna`.
    pub fn em(&self, p: V3, perna: f64) -> V3 {
        geo3d::mul(geo3d::add(self.fu, cross(self.teta, geo3d::sub(p, self.centro))), perna)
    }

    /// Força e momento no centro, somados de volta pelas linhas (integral exata de Simpson).
    pub fn soma(&self, linhas: &[Linha]) -> (V3, V3) {
        let (mut f, mut m) = ([0.; 3], [0.; 3]);
        for l in linhas {
            let d = geo3d::dist(l.a, l.b);
            for (t, w) in [(0., 1. / 6.), (0.5, 4. / 6.), (1., 1. / 6.)] {
                let p = geo3d::lerp(l.a, l.b, t);
                let q = self.em(p, l.perna);
                f = soma(f, q, w * d);
                m = soma(m, cross(geo3d::sub(p, self.centro), q), w * d);
            }
        }
        (f, m)
    }

    pub fn comprimento_ponderado(&self) -> f64 {
        self.peso
    }
}

/// Peça no espaço, com o sólido no referencial dela.
struct Peca<'a> {
    m: &'a MemberSolid,
    lo: V3,
    hi: V3,
    barra: bool,
    nome: String,
    /// feita na primeira pergunta
    malha: OnceCell<Option<Malha>>,
}

impl Peca<'_> {
    fn local(&self, p: V3) -> V3 {
        let d = geo3d::sub(p, self.m.frame.origin);
        [geo3d::dot(d, self.m.frame.x), geo3d::dot(d, self.m.frame.y()), geo3d::dot(d, self.m.frame.normal)]
    }
    fn perto(&self, l: V3) -> bool {
        (0..3).all(|k| l[k] > self.lo[k] - 1e-6 && l[k] < self.hi[k] + 1e-6)
    }
    fn malha(&self) -> Option<&Malha> {
        self.malha.get_or_init(|| Malha::de(&self.m.shape)).as_ref()
    }
    /// distância com sinal (negativa dentro) de um ponto do mundo
    fn dentro(&self, p: V3) -> Option<f64> {
        let l = self.local(p);
        if !self.perto(l) {
            return None;
        }
        self.malha()?.profundidade(l)
    }
    /// quanto de material há de `p` no sentido `dir` (até 80 mm)
    fn espessura(&self, p: V3, dir: V3) -> Option<f64> {
        const INICIO: f64 = 0.25;
        let l = self.local(soma(p, dir, INICIO));
        if !self.perto(l) {
            return None;
        }
        let malha = self.malha()?;
        if !malha.contem(l) {
            return None;
        }
        // a direção no referencial da peça
        let d = geo3d::sub(self.local(soma(p, dir, 1.)), self.local(p));
        Some((INICIO + malha.ate_sair(l, d)?).min(80.))
    }
}

/// Trecho com as peças dos dois lados.
struct Trecho {
    linha: Linha,
    ua: V3,
    ub: V3,
    cordao: usize,
    a: Option<usize>,
    b: Option<usize>,
}

impl Trecho {
    fn comp(&self) -> f64 {
        geo3d::dist(self.linha.a, self.linha.b)
    }
    fn lado(&self, p: usize) -> Option<V3> {
        if self.a == Some(p) {
            Some(self.ua)
        } else if self.b == Some(p) {
            Some(self.ub)
        } else {
            None
        }
    }
}

/// Uma ponta de barra e o que é soldado nela.
#[derive(Default)]
struct PontaSoldada {
    /// trechos do contorno de topo
    topo: Vec<usize>,
    /// trechos ao longo da barra
    lado: Vec<usize>,
    chapas: BTreeSet<usize>,
    /// barras em que esta ponta encosta
    barras: BTreeSet<usize>,
    /// ponta soldada pelo lado numa única barra: só vale se o equilíbrio do nó permitir
    so_de_lado: bool,
}

fn nome_da_peca(doc: &Document, m: &MemberSolid) -> String {
    let base = doc.name_of(m.feature);
    match m.kind {
        StructItem::Member => format!("{base}, barra {}", m.index + 1),
        _ if base == m.name => base,
        _ => format!("{base}: {}", m.name),
    }
}

fn secao_de_tubo(doc: &Document, id: Id) -> Option<SectionKind> {
    match doc.feature(id).map(|f| &f.kind) {
        Some(FeatureKind::StructMember(m)) if matches!(m.kind, SectionKind::TuboQuadrado | SectionKind::TuboRetangular | SectionKind::TuboRedondo) => Some(m.kind),
        _ => None,
    }
}

/// O tubo `o` que recebe o grupo de cordões, visto da solda.
struct NaFace {
    banzo: Banzo,
    /// para fora da face soldada
    normal: V3,
    /// largura e comprimento, no tubo que recebe, do contorno soldado
    largura: f64,
    ao_longo: f64,
}

fn na_face(o: &Peca, redondo: bool, linhas: &[Linha], c: V3) -> Option<NaFace> {
    let l = o.local(c);
    let meio = [(o.lo[0] + o.hi[0]) / 2., (o.lo[1] + o.hi[1]) / 2.];
    let lado = [o.hi[0] - o.lo[0], o.hi[1] - o.lo[1]];
    let d = [l[0] - meio[0], l[1] - meio[1]];
    let f = &o.m.frame;
    let (normal, b, h) = if redondo {
        (geo3d::unit(geo3d::add(geo3d::mul(f.x, d[0]), geo3d::mul(f.y(), d[1])))?, lado[0], lado[0])
    } else if d[0].abs() * lado[1] >= d[1].abs() * lado[0] {
        (geo3d::mul(f.x, d[0].signum()), lado[1], lado[0])
    } else {
        (geo3d::mul(f.y(), d[1].signum()), lado[0], lado[1])
    };
    // o ponto da face no meio dela, na altura da solda, e a parede medida para dentro
    let eixo = soma(soma(soma(f.origin, f.x, meio[0]), f.y(), meio[1]), f.normal, l[2]);
    let t = o.espessura(soma(eixo, normal, h / 2.), geo3d::mul(normal, -1.))?;
    let atravessado = cross(f.normal, normal);
    let extensao = |dir: V3| {
        let v = linhas.iter().flat_map(|x| [x.a, x.b]).map(|p| geo3d::dot(p, dir));
        let (a, z) = v.fold((f64::MAX, f64::MIN), |(a, z), x| (a.min(x), z.max(x)));
        z - a
    };
    let banzo = if redondo { Banzo::Redondo { d: b, t } } else { Banzo::Retangular { b, h, t } };
    Some(NaFace { banzo, normal, largura: extensao(atravessado), ao_longo: extensao(f.normal) })
}

/// Tensão do tubo que recebe como fração do escoamento: os maiores N e M dele no pórtico.
fn tensao_do_banzo(origem: &[(Id, usize)], r: &Resultado, o: &MemberSolid, banzo: Banzo, fy: f64) -> f64 {
    let (mut n, mut m) = (0f64, 0f64);
    for (k, rb) in r.barras.iter().enumerate() {
        if origem.get(k) == Some(&(o.feature, o.index)) {
            for i in [0, 6] {
                n = n.max(rb.pontas[i].abs());
                m = m.max(rb.pontas[i + 4].hypot(rb.pontas[i + 5]));
            }
        }
    }
    let (area, w) = match banzo {
        Banzo::Retangular { b, h, t } => {
            let w = |b: f64, h: f64| (b * h.powi(3) - (b - 2. * t) * (h - 2. * t).powi(3)) / 12. / (h / 2.);
            (b * h - (b - 2. * t) * (h - 2. * t), w(b, h).min(w(h, b)))
        }
        Banzo::Redondo { d, t } => {
            let di = d - 2. * t;
            (std::f64::consts::PI / 4. * (d * d - di * di), std::f64::consts::PI * (d.powi(4) - di.powi(4)) / (32. * d))
        }
    };
    n / (fy * area) + m / (fy * w)
}

/// Força e momento (no ponto `c`) que o resto da estrutura faz na barra pela ponta indicada, com o
/// corte na altura de `c`.
pub(crate) fn esforco_na_ponta(p: &Portico, r: &Resultado, trechos: &[usize], fim: bool, c: V3) -> (V3, V3) {
    // o trecho do pórtico que contém o corte; os que ficam entre ele e a ponta já descarregaram nele
    let pos = |k: usize| {
        let b = &p.barras[k];
        let (a, z) = (p.nos[b.i].p, r.barras[k].eixos[0]);
        geo3d::dot(geo3d::sub(c, a), z)
    };
    let ordem: Vec<usize> = if fim { trechos.iter().rev().copied().collect() } else { trechos.to_vec() };
    let k = ordem.iter().copied().find(|k| if fim { pos(*k) >= 0. } else { pos(*k) <= r.barras[*k].comprimento }).unwrap_or(*ordem.last().unwrap());
    let (b, rb) = (&p.barras[k], &r.barras[k]);
    let l = rb.comprimento;
    let s = pos(k).clamp(0., l);
    let g = |o: usize| {
        let v = [rb.pontas[o], rb.pontas[o + 1], rb.pontas[o + 2]];
        [0, 1, 2].map(|i| rb.eixos[0][i] * v[0] + rb.eixos[1][i] * v[1] + rb.eixos[2][i] * v[2])
    };
    let (no, f0, m0, toco) = if fim { (p.nos[b.j].p, g(6), g(9), l - s) } else { (p.nos[b.i].p, g(0), g(3), s) };
    let corte = soma(p.nos[b.i].p, rb.eixos[0], s);
    let carga = geo3d::mul(b.q, toco);
    let f = geo3d::add(f0, carga);
    let m = geo3d::add(geo3d::add(m0, cross(geo3d::sub(no, c), f0)), cross(geo3d::sub(geo3d::lerp(no, corte, 0.5), c), carga));
    (f, m)
}

/// Verifica os cordões com o pórtico já analisado. `origem` diz de que (comando, linha) veio cada barra.
pub fn verificar(doc: &Document, p: &Portico, origem: &[(Id, usize)], r: &Resultado, op: &Opcoes) -> Vec<SoldaVerificada> {
    TEMPOS.with(|t| t.borrow_mut().clear());
    rodar(doc, Ok((p, origem, r)), op, &[])
}

/// Como `verificar`, com os comandos que a análise deixou fora (chapas de piso, chapas de apoio): no
/// cordão, eles valem como chapa. As barras de `p` além de `origem` são as ligações por encosto.
pub fn verificar_com_chapas(doc: &Document, p: &Portico, origem: &[(Id, usize)], r: &Resultado, op: &Opcoes, chapas: &[Id]) -> Vec<SoldaVerificada> {
    TEMPOS.with(|t| t.borrow_mut().clear());
    rodar(doc, Ok((p, origem, r)), op, chapas)
}

/// Verifica com os apoios e as cargas guardados na peça. Sem pórtico que dê para analisar, todo cordão
/// volta como não verificado, com o motivo.
pub fn verificar_documento(doc: &Document, op: &Opcoes) -> Vec<SoldaVerificada> {
    let _memoria = crate::lembrar_estrutura();
    TEMPOS.with(|t| t.borrow_mut().clear());
    let t = Instant::now();
    // membros, cordões e avisos de uma vez só (nada a calcular se a memória veio semeada)
    aquecer_estrutura(doc);
    let t = marcar("calculo_da_peca", t);
    let analise = analisar_caso(doc);
    marcar("portico", t);
    match analise {
        Ok((p, origem, r)) => {
            let sem_carga = p.nos.iter().all(|n| n.carga.iter().all(|x| *x == 0.)) && p.barras.iter().all(|b| b.q == [0.; 3]);
            if sem_carga {
                return rodar(doc, Err("sem carga: ponha a carga na janela do pórtico".into()), op, &[]);
            }
            rodar(doc, Ok((&p, &origem, &r)), op, &[])
        }
        Err(e) => rodar(doc, Err(e), op, &[]),
    }
}

/// O pórtico da peça analisado, com os apoios e as cargas guardados nela.
pub(crate) fn analisar_caso(doc: &Document) -> Result<(Portico, Vec<(Id, usize)>, Resultado), String> {
    crate::st_portico_doc::portico_do_documento(doc).and_then(|(p, o)| {
        if p.nos.iter().all(|n| n.apoio.iter().all(|x| !x)) {
            return Err("sem apoio: marque os apoios na janela do pórtico".into());
        }
        let (p, o) = so_o_apoiado(p, o);
        let r = crate::st_portico::analisar(&p)?;
        Ok((p, o, r))
    })
}

/// Tira as barras que não têm caminho até um apoio: sozinhas elas seriam um mecanismo e derrubariam a
/// análise da estrutura inteira. A solda delas volta como não verificada.
fn so_o_apoiado(p: Portico, origem: Vec<(Id, usize)>) -> (Portico, Vec<(Id, usize)>) {
    let mut chega: Vec<bool> = p.nos.iter().map(|n| n.apoio.iter().any(|x| *x)).collect();
    while let Some(b) = p.barras.iter().find(|b| chega[b.i] != chega[b.j]) {
        (chega[b.i], chega[b.j]) = (true, true);
    }
    let mut novo = vec![0; p.nos.len()];
    let mut nos = vec![];
    for (k, n) in p.nos.into_iter().enumerate() {
        novo[k] = nos.len();
        if chega[k] {
            nos.push(n);
        }
    }
    let (barras, origem) = p.barras.into_iter().zip(origem).filter(|(b, _)| chega[b.i]).map(|(b, o)| (crate::st_portico::Barra { i: novo[b.i], j: novo[b.j], ..b }, o)).unzip();
    (Portico { nos, barras }, origem)
}

type Analise<'a> = (&'a Portico, &'a [(Id, usize)], &'a Resultado);

fn rodar(doc: &Document, analise: Result<Analise, String>, op: &Opcoes, chapas: &[Id]) -> Vec<SoldaVerificada> {
    let _memoria = crate::lembrar_estrutura();
    let t = Instant::now();
    let avisos_dos_comandos = aquecer_estrutura(doc);
    let cordoes = weld_beads(doc);
    let solidos = structural_members(doc);
    let pecas: Vec<Peca> = solidos
        .iter()
        .filter(|m| matches!(m.kind, StructItem::Member | StructItem::Plate | StructItem::Gusset))
        .filter_map(|m| {
            let (lo, hi) = m.shape.bbox()?;
            Some(Peca { m, lo, hi, barra: m.kind == StructItem::Member && !chapas.contains(&m.feature), nome: nome_da_peca(doc, m), malha: OnceCell::new() })
        })
        .collect();
    let dono = |p: V3| {
        pecas.iter().enumerate().filter_map(|(i, q)| q.dentro(p).map(|d| (i, d))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0)
    };

    // 1. trechos e as peças dos dois lados
    let mut trechos: Vec<Trecho> = vec![];
    for (ci, c) in cordoes.iter().enumerate() {
        // folga acima de 1,5 mm come a perna (fonte em procedencia.md)
        let perna = if c.folga > 1.5 { (c.perna - c.folga).max(0.) } else { c.perna };
        for cam in &c.caminhos {
            let mut pares: BTreeMap<usize, (Option<usize>, Option<usize>)> = BTreeMap::new();
            for w in cam.trechos.iter().flat_map(|t| t.pts.windows(2)) {
                let meio = geo3d::lerp(w[0], w[1], 0.5);
                if geo3d::dist(w[0], w[1]) < 1e-6 {
                    continue;
                }
                let Some(k) = (0..cam.pernas.len().min(cam.pts.len() - 1)).min_by(|i, j| {
                    let d = |k: usize| distancia_ao_segmento(meio, cam.pts[k], cam.pts[k + 1]);
                    d(*i).total_cmp(&d(*j))
                }) else { continue };
                let (ua, ub) = cam.pernas[k];
                let (a, b) = *pares.entry(k).or_insert_with(|| {
                    let achar = |u: V3, v: V3, folga: f64| [0.5, 1., 0.2].iter().find_map(|d| dono(soma(soma(meio, u, *d), v, -(*d + folga))));
                    (achar(ua, ub, c.folga), achar(ub, ua, 0.))
                });
                trechos.push(Trecho { linha: Linha { a: w[0], b: w[1], perna }, ua, ub, cordao: ci, a, b });
            }
        }
    }

    let t = marcar("quem_cada_cordao_une", t);

    // 2. pares de peças e as pontas de barra
    let mut pares: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (i, t) in trechos.iter().enumerate() {
        if let (Some(a), Some(b)) = (t.a, t.b) {
            if a != b {
                pares.entry((a.min(b), a.max(b))).or_default().push(i);
            }
        }
    }
    // a ponta mais perto do cordão e quanto a perna corre para dentro da barra
    let na_ponta = |m: usize, idx: &[usize]| -> Option<(bool, f64, bool)> {
        let q = &pecas[m];
        let zs = idx.iter().flat_map(|i| [trechos[*i].linha.a, trechos[*i].linha.b]).map(|p| q.local(p)[2]);
        let (mut z0, mut z1) = (f64::MAX, f64::MIN);
        zs.for_each(|z| (z0, z1) = (z0.min(z), z1.max(z)));
        let (di, df) = (z0 - q.lo[2], q.hi[2] - z1);
        let fim = df < di;
        let lado = (q.hi[0] - q.lo[0]).max(q.hi[1] - q.lo[1]);
        let para_dentro = geo3d::mul(q.m.frame.normal, if fim { -1. } else { 1. });
        let (mut s, mut l) = (0., 0.);
        for i in idx {
            let t = &trechos[*i];
            s += t.comp() * geo3d::dot(t.lado(m)?, para_dentro);
            l += t.comp();
        }
        // o último diz se o cordão corre ao longo da barra, em vez de ficar na ponta
        (di.min(df) <= lado + 10.).then_some((fim, s / f64::max(l, 1e-9), z1 - z0 > 2. * lado))
    };
    let mut pontas: BTreeMap<(usize, bool), PontaSoldada> = BTreeMap::new();
    let mut motivo: BTreeMap<usize, String> = BTreeMap::new();
    // chapas e quem mais elas seguram: barras contínuas
    let mut apoios: BTreeMap<usize, Vec<(usize, Vec<usize>)>> = BTreeMap::new();
    let mut entre_chapas: Vec<(usize, usize)> = vec![];
    // barra com a ponta soldada de lado em outra: (barra, é o fim) → parceiras e trechos
    let mut de_lado: BTreeMap<(usize, bool), Vec<(usize, Vec<usize>)>> = BTreeMap::new();
    // pares barra e chapa com a barra de topo na chapa
    let mut de_topo: BTreeSet<usize> = BTreeSet::new();
    for ((a, b), idx) in &pares {
        for (m, c) in [(*a, *b), (*b, *a)] {
            if pecas[m].barra && !pecas[c].barra && na_ponta(m, idx).is_some_and(|x| x.1 > 0.3) {
                de_topo.insert(c);
            }
        }
    }
    for ((a, b), idx) in &pares {
        match (pecas[*a].barra, pecas[*b].barra) {
            (true, true) => {
                let topo = |m: usize| na_ponta(m, idx).filter(|x| x.1 > 0.3);
                let (ta, tb) = (topo(*a), topo(*b));
                let mut achou = false;
                for (m, outro, eu, dele) in [(*a, *b, ta, tb), (*b, *a, tb, ta)] {
                    let Some((fim, forca, _)) = eu else { continue };
                    if dele.is_some_and(|d| d.1 > forca + 0.05) {
                        continue;
                    }
                    let e = pontas.entry((m, fim)).or_default();
                    e.topo.extend(idx);
                    e.barras.insert(outro);
                    achou = true;
                }
                if !achou {
                    idx.iter().for_each(|i| drop(motivo.insert(*i, "as duas barras estão soldadas de lado, sem ponta no cordão: o pórtico não diz que força passa".into())));
                    // uma termina no cordão e a outra passa: a força da ponta toda vai por ele
                    let (na, nb) = (na_ponta(*a, idx), na_ponta(*b, idx));
                    match (na, nb) {
                        (Some((fim, ..)), None) => de_lado.entry((*a, fim)).or_default().push((*b, idx.clone())),
                        (None, Some((fim, ..))) => de_lado.entry((*b, fim)).or_default().push((*a, idx.clone())),
                        _ => {}
                    }
                }
            }
            (false, false) => {
                entre_chapas.push((*a, *b));
                idx.iter().for_each(|i| drop(motivo.insert(*i, "cordão entre duas chapas: a parte da força que passa por ele não sai do pórtico".into())));
            }
            (ea, _) => {
                let (m, c) = if ea { (*a, *b) } else { (*b, *a) };
                // peça fora da análise soldada ao longo da barra não é ligação de ponta
                let fora = chapas.contains(&pecas[c].m.feature);
                match na_ponta(m, idx) {
                    Some((fim, forca, longo)) if (forca > 0.3 || !de_topo.contains(&c)) && !(fora && longo) => {
                        let e = pontas.entry((m, fim)).or_default();
                        if forca > 0.3 {
                            e.topo.extend(idx);
                        } else {
                            e.lado.extend(idx);
                        }
                        e.chapas.insert(c);
                    }
                    _ => apoios.entry(c).or_default().push((m, idx.clone())),
                }
            }
        }
    }

    for (k, v) in de_lado {
        // duas parceiras, ou outro cordão na mesma ponta, dividem a força: fica o motivo
        let [(outra, idx)] = v.as_slice() else { continue };
        if pontas.contains_key(&k) {
            continue;
        }
        idx.iter().for_each(|i| drop(motivo.remove(i)));
        let e = pontas.entry(k).or_default();
        e.lado.extend(idx);
        e.barras.insert(*outra);
        e.so_de_lado = true;
    }

    // 3. grupos: a ponta de cada barra e, depois das chapas, o cordão que as prende na barra que segue
    struct Carga {
        idx: Vec<usize>,
        /// pontas que descarregam no grupo
        de: Vec<(usize, bool)>,
        /// barra em que o grupo termina
        ate: BTreeSet<usize>,
    }
    let mut grupos: Vec<Carga> = vec![];
    for (k, e) in &pontas {
        let reforco = !e.topo.is_empty();
        grupos.push(Carga { idx: if reforco { e.topo.clone() } else { e.lado.clone() }, de: vec![*k], ate: e.barras.clone() });
        if reforco {
            e.lado.iter().for_each(|i| drop(motivo.insert(*i, "cordão de reforço junto do contorno da ponta: a divisão da força entre os dois não é calculada, e o contorno foi verificado com a força inteira".into())));
        }
    }
    // chapas ligadas pela mesma ponta ou por solda entre elas trabalham juntas
    let mut conjunto: Vec<usize> = (0..pecas.len()).collect();
    fn raiz(c: &[usize], mut i: usize) -> usize {
        while c[i] != i {
            i = c[i];
        }
        i
    }
    let ligar = |a: usize, b: usize, c: &mut Vec<usize>| {
        let (x, y) = (raiz(c, a), raiz(c, b));
        c[x] = y;
    };
    for e in pontas.values() {
        let mut it = e.chapas.iter();
        if let Some(p0) = it.next() {
            it.for_each(|x| ligar(*p0, *x, &mut conjunto));
        }
    }
    entre_chapas.iter().for_each(|(a, b)| ligar(*a, *b, &mut conjunto));
    let mut depois: BTreeMap<usize, Vec<(usize, Vec<usize>)>> = BTreeMap::new();
    for (c, v) in apoios {
        depois.entry(raiz(&conjunto, c)).or_default().extend(v);
    }
    for (raiz_c, v) in depois {
        let de: Vec<(usize, bool)> = pontas.iter().filter(|(_, e)| e.chapas.iter().any(|c| raiz(&conjunto, *c) == raiz_c)).map(|(k, _)| *k).collect();
        let ate: BTreeSet<usize> = v.iter().map(|x| x.0).collect();
        let idx: Vec<usize> = v.into_iter().flat_map(|x| x.1).collect();
        if de.is_empty() {
            idx.iter().for_each(|i| drop(motivo.insert(*i, "a chapa é soldada no meio da barra e nenhuma ponta de barra chega nela: o pórtico não diz que força passa".into())));
        } else if ate.len() > 1 {
            idx.iter().for_each(|i| drop(motivo.insert(*i, "a chapa é soldada em mais de uma barra contínua: o caminho da força se divide e não é calculado".into())));
        } else {
            grupos.push(Carga { idx, de, ate });
        }
    }

    // 4. esforço e divisão, por grupo
    struct Conta {
        g: Grupo,
        f: V3,
        m: V3,
        eixo: V3,
        ponta: (Id, usize, bool),
        avisos: Vec<String>,
        total: f64,
        parede: Option<Parede>,
    }
    let mut contas: BTreeMap<usize, Vec<Conta>> = BTreeMap::new();
    let mut por_que: BTreeMap<usize, String> = BTreeMap::new();
    let mut do_grupo: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (gi, g) in grupos.iter().enumerate() {
        let linhas: Vec<Linha> = g.idx.iter().map(|i| trechos[*i].linha).collect();
        g.idx.iter().for_each(|i| do_grupo.entry(*i).or_default().push(gi));
        let feito = (|| -> Result<Conta, String> {
            let (p, origem, r) = analise.as_ref().map_err(|e| e.clone())?;
            let c = centro(&linhas).ok_or("a folga entre as peças é maior que a perna: não sobra filete")?;
            let (mut f, mut m) = ([0.; 3], [0.; 3]);
            for (peca, fim) in &g.de {
                let s = pecas[*peca].m;
                let ks: Vec<usize> = (0..origem.len()).filter(|k| origem[*k] == (s.feature, s.index)).collect();
                if ks.is_empty() {
                    return Err(format!("{} não entra no pórtico: é curva, foi deixada de fora ou não tem caminho até um apoio", pecas[*peca].nome));
                }
                let ponta_no = if *fim { p.barras[*ks.last().unwrap()].j } else { p.barras[ks[0]].i };
                // nós da barra entre a ponta e o cordão
                let z = pecas[*peca].m.frame.normal;
                let s_c = geo3d::dot(geo3d::sub(c, p.nos[ponta_no].p), z);
                let toco: Vec<usize> = ks
                    .iter()
                    .flat_map(|k| [p.barras[*k].i, p.barras[*k].j])
                    .filter(|n| {
                        let s = geo3d::dot(geo3d::sub(p.nos[*n].p, p.nos[ponta_no].p), z);
                        *n == ponta_no || if *fim { s >= s_c.min(0.) - 1e-6 } else { s <= s_c.max(0.) + 1e-6 }
                    })
                    .collect();
                for o in &g.ate {
                    let so = pecas[*o].m;
                    let do_outro = |n: usize| (0..origem.len()).any(|k| origem[k] == (so.feature, so.index) && (p.barras[k].i == n || p.barras[k].j == n));
                    // o nó é comum às duas, ou uma ligação por encosto vai de uma à outra
                    let liga = (0..origem.len()).any(|k| origem[k] == (so.feature, so.index) && (toco.contains(&p.barras[k].i) || toco.contains(&p.barras[k].j)))
                        || p.barras.iter().skip(origem.len()).any(|b| (toco.contains(&b.i) && do_outro(b.j)) || (toco.contains(&b.j) && do_outro(b.i)));
                    if !liga {
                        return Err(format!("no pórtico a linha de {} não chega à de {}: leve a linha até o eixo da outra barra e encurte só o tubo", pecas[*peca].nome, pecas[*o].nome));
                    }
                }
                if pontas.get(&(*peca, *fim)).is_some_and(|e| e.so_de_lado) {
                    let no = &p.nos[ponta_no];
                    let de_outra = |k: usize| origem.get(k).is_some_and(|x| *x != (s.feature, s.index) && !g.ate.iter().any(|o| *x == (pecas[*o].m.feature, pecas[*o].m.index)));
                    let dividida = no.apoio.iter().any(|x| *x) || (0..p.barras.len()).any(|k| (p.barras[k].i == ponta_no || p.barras[k].j == ponta_no) && de_outra(k));
                    if dividida {
                        return Err(format!("a ponta de {} é soldada de lado, mas no nó dela há apoio ou outra barra: a força se divide e não é calculada", pecas[*peca].nome));
                    }
                }
                let grau = p.barras.iter().filter(|b| b.i == ponta_no || b.j == ponta_no).count();
                let no = &p.nos[ponta_no];
                if g.ate.is_empty() && grau == 1 && no.apoio.iter().all(|x| !x) && no.carga.iter().all(|x| *x == 0.) {
                    return Err(format!("a ponta de {} está solta no pórtico: marque o apoio ou a carga nela", pecas[*peca].nome));
                }
                let (fi, mi) = esforco_na_ponta(p, r, &ks, *fim, c);
                f = geo3d::add(f, fi);
                m = geo3d::add(m, mi);
            }
            let (peca, fim) = g.de[0];
            let s = pecas[peca].m;
            let avisos = vec![];
            let mut face = None;
            if let Some((o, secao)) = g.ate.iter().find_map(|o| secao_de_tubo(doc, pecas[*o].m.feature).map(|k| (*o, k))) {
                let de = pontas.get(&g.de[0]);
                // a barra chega de topo na face, ou o que encosta nela é uma chapa
                let de_topo = de.is_some_and(|e| e.barras.contains(&o) && !e.topo.is_empty());
                let de_lado = de.is_some_and(|e| e.barras.contains(&o) && e.topo.is_empty());
                let chapa = !de.is_some_and(|e| e.barras.contains(&o));
                face = Some(match na_face(&pecas[o], secao == SectionKind::TuboRedondo, &linhas, c) {
                    None => Parede::nao_verificada("a parede do tubo não pôde ser medida"),
                    Some(_) if de_lado => Parede::nao_verificada("barra soldada de lado na face do tubo: sem fórmula aqui"),
                    Some(nf) => {
                        let sen = geo3d::norm(cross(s.frame.normal, pecas[o].m.frame.normal));
                        let ramo = secao_de_tubo(doc, s.feature);
                        let pe = if de_topo {
                            let q = &pecas[peca];
                            let z = q.local(c)[2].clamp(q.lo[2] + 5., (q.hi[2] - 5.).max(q.lo[2] + 5.));
                            let ponto = soma(soma(soma(q.m.frame.origin, q.m.frame.x, q.hi[0]), q.m.frame.y(), (q.lo[1] + q.hi[1]) / 2.), q.m.frame.normal, z);
                            match (ramo, q.espessura(ponto, geo3d::mul(q.m.frame.x, -1.))) {
                                (Some(k), Some(tb)) => Ok(Pe::Tubo { bb: nf.largura, hb: nf.ao_longo * sen, tb, sen, redondo: k == SectionKind::TuboRedondo }),
                                _ => Err("o que chega na face não é um tubo: sem fórmula aqui"),
                            }
                        } else if chapa && nf.ao_longo <= nf.largura / 4. {
                            Ok(Pe::Chapa { bp: nf.largura, tp: nf.ao_longo })
                        } else {
                            Err("chapa ao longo do tubo ou de área na face: sem fórmula aqui")
                        };
                        match pe {
                            Err(e) => Parede::nao_verificada(e),
                            Ok(pe) => {
                                // `f` e `m` são o que o tubo faz no que chega: empurrar para fora é compressão
                                let esforco = Esforco {
                                    p: geo3d::dot(f, nf.normal),
                                    m_no_plano: geo3d::dot(m, cross(pecas[o].m.frame.normal, nf.normal)).abs(),
                                    m_fora: geo3d::dot(m, pecas[o].m.frame.normal).abs(),
                                    u: tensao_do_banzo(origem, r, pecas[o].m, nf.banzo, op.fy),
                                };
                                parede::verificar(nf.banzo, pe, esforco, op.fy)
                            }
                        }
                    }
                });
            }
            let g = dividir(&linhas, f, m)?;
            Ok(Conta { g, f, m, eixo: geo3d::mul(s.frame.normal, if fim { 1. } else { -1. }), ponta: (s.feature, s.index, fim), avisos, total: linhas.iter().map(|l| geo3d::dist(l.a, l.b)).sum(), parede: face })
        })();
        match feito {
            Ok(c) => contas.entry(gi).or_default().push(c),
            Err(e) => drop(por_que.insert(gi, e)),
        }
    }

    let t = marcar("esforcos_por_grupo", t);

    // 5. uma linha por (cordão, par de peças)
    let mut saida = vec![];
    let mut chaves: BTreeMap<(usize, Option<usize>, Option<usize>), Vec<usize>> = BTreeMap::new();
    for (i, t) in trechos.iter().enumerate() {
        let (a, b) = (t.a.min(t.b), t.a.max(t.b));
        chaves.entry((t.cordao, a, b)).or_default().push(i);
    }
    for ((ci, a, b), idx) in chaves {
        let c = &cordoes[ci];
        let nome_de = |p: Option<usize>| p.map_or("peça não identificada".to_string(), |p| pecas[p].nome.clone());
        let mut s = SoldaVerificada {
            feature: c.feature,
            nome: doc.name_of(c.feature),
            pecas: [nome_de(a), nome_de(b)],
            perna: c.perna,
            comprimento: idx.iter().map(|i| trechos[*i].comp()).sum(),
            estado: Estado::NaoVerificada(String::new()),
            ponta: None,
            centro: centro(&idx.iter().map(|i| Linha { perna: 1., ..trechos[*i].linha }).collect::<Vec<_>>()).unwrap_or_default(),
            forca: [0.; 3],
            momento: [0.; 3],
            n: 0.,
            v: 0.,
            t: 0.,
            m: 0.,
            pior_ponto: [0.; 3],
            q: 0.,
            q_rd: 0.,
            aproveitamento: None,
            perna_necessaria: None,
            espessura: None,
            conta: String::new(),
            avisos: vec![],
            linhas: idx.iter().map(|i| [trechos[*i].linha.a, trechos[*i].linha.b]).collect(),
            parede: None,
        };
        // ângulo entre as pernas e a garganta que ele deixa
        let abertura = idx.iter().map(|i| geo3d::dot(trechos[*i].ua, trechos[*i].ub).clamp(-1., 1.).acos().to_degrees());
        let (mut amin, mut amax) = (180f64, 0f64);
        abertura.for_each(|x| (amin, amax) = (amin.min(x), amax.max(x)));
        // espessura das duas peças no maior trecho
        let maior = idx.iter().copied().max_by(|x, y| trechos[*x].comp().total_cmp(&trechos[*y].comp())).unwrap();
        let t = &trechos[maior];
        let meio = geo3d::lerp(t.linha.a, t.linha.b, 0.5);
        for (p, u, v) in [(t.a, t.ua, t.ub), (t.b, t.ub, t.ua)] {
            let Some(p) = p else { continue };
            // normal da face para dentro da peça
            let Some(n) = geo3d::unit(geo3d::sub(geo3d::mul(u, geo3d::dot(u, v)), v)) else { continue };
            let dentro = soma(meio, u, (c.perna / 2.).min(2.));
            let ao_longo = pecas[p].espessura(soma(soma(meio, u, 0.1), n, 0.5), u);
            if let Some(e) = pecas[p].espessura(dentro, n) {
                // cordão na borda da chapa: a perna corre pela espessura, e a normal dá a largura
                let borda = ao_longo.filter(|a| e > 3. * a);
                if let Some(a) = borda {
                    let max = perna_maxima(a + 0.1);
                    if c.perna > max + 0.05 {
                        s.avisos.push(format!("perna de {:.1} mm acima da máxima de {max:.1} mm na borda de uma peça de {:.2} mm", c.perna, a + 0.1));
                    }
                }
                let e = borda.map_or(e, |a| a + 0.1);
                s.espessura = Some(s.espessura.map_or(e, |x: f64| x.min(e)));
            }
        }
        if let Some(e) = s.espessura {
            let min = perna_minima(e - 0.02);
            if c.perna < min - 1e-6 {
                s.avisos.push(format!("perna de {:.1} mm abaixo da mínima de {min:.0} mm para peça de {e:.2} mm", c.perna));
            }
        }
        if c.folga > 1.5 {
            s.avisos.push(format!("folga de {:.1} mm entre as peças: a conta usa a perna menos a folga", c.folga));
        }
        if c.caminhos.iter().flat_map(|k| &k.trechos).any(|x| x.comprimento < (4. * c.perna).max(40.) - 1e-6) {
            s.avisos.push(format!("há trecho com menos de {:.0} mm, o comprimento mínimo de um filete que trabalha", (4. * c.perna).max(40.)));
        }
        let gs: BTreeSet<usize> = idx.iter().filter_map(|i| do_grupo.get(i)).flatten().copied().collect();
        let sem = if a.is_none() || b.is_none() {
            // peça atrás das duas pernas: as faces estão rentes e a aresta não tem canto para filete
            let rente = dono(soma(soma(meio, t.ua, -0.5), t.ub, -0.5)).is_some_and(|x| Some(x) != a && Some(x) != b);
            Some(if rente {
                "as faces das peças estão rentes nesta aresta: não há canto para filete, é solda de topo ou em chanfro, não verificada".to_string()
            } else {
                format!("um lado do cordão cai fora das peças em ({:.0}; {:.0}; {:.0}): a chapa ou a cantoneira passa da borda da outra peça, as faces são rentes ou a folga é grande", meio[0], meio[1], meio[2])
            })
        } else if a == b {
            Some("o cordão une uma peça a ela mesma".to_string())
        } else if amin < 59.5 || amax > 135.5 {
            Some(if amin < 59.5 {
                format!("ângulo de {amin:.0}° entre as peças, abaixo dos 60° do filete comum: a garganta em ângulo agudo pede a redução da raiz da norma de soldagem, que o programa não tem")
            } else {
                format!("ângulo de {amax:.0}° entre as peças, acima dos 135° em que o cordão ainda é filete")
            })
        } else if let (Err(e), true) = (&analise, true) {
            Some(e.clone())
        } else {
            idx.iter().find_map(|i| motivo.get(i).cloned())
        };
        if let Some(e) = sem {
            s.estado = Estado::NaoVerificada(e);
            saida.push(s);
            continue;
        }
        // garganta: 0,7 da perna no canto reto; menor no canto aberto e no cordão côncavo
        let mut k = (amax.to_radians() / 2.).cos().min(0.7) / 0.7;
        if c.formato == BeadShape::Concavo {
            k = k.min(0.495 / 0.7);
        }
        let mut erros = vec![];
        for gi in &gs {
            if let Some(e) = por_que.get(gi) {
                erros.push(e.clone());
            }
            for ct in contas.get(gi).into_iter().flatten() {
                // a parede que mais trabalha, ou a que ficou por verificar
                if let Some(p) = &ct.parede {
                    if s.parede.as_ref().is_none_or(|x| p.aproveitamento.unwrap_or(0.) > x.aproveitamento.unwrap_or(0.)) {
                        s.parede = Some(p.clone());
                    }
                }
                let (mut q, mut onde, mut perna) = (-1., [0.; 3], c.perna);
                for i in &idx {
                    let l = trechos[*i].linha;
                    for p in [l.a, l.b] {
                        let x = geo3d::norm(ct.g.em(p, l.perna));
                        if x > q {
                            (q, onde, perna) = (x, p, l.perna);
                        }
                    }
                }
                let (rd, conta) = filete(perna, k, op);
                let u = q / rd;
                if s.aproveitamento.is_some_and(|x| x >= u) {
                    continue;
                }
                let (n, t) = (geo3d::dot(ct.f, ct.eixo), geo3d::dot(ct.m, ct.eixo));
                s.aproveitamento = Some(u);
                s.estado = if u > 1. { Estado::Reprovada } else { Estado::Verificada };
                (s.forca, s.momento, s.centro, s.ponta) = (ct.f, ct.m, ct.g.centro, Some(ct.ponta));
                s.n = n;
                s.v = geo3d::norm(soma(ct.f, ct.eixo, -n));
                s.t = t;
                s.m = geo3d::norm(soma(ct.m, ct.eixo, -t));
                (s.pior_ponto, s.q, s.q_rd) = (onde, q, rd);
                s.perna_necessaria = Some(perna * u + (c.perna - perna));
                // sem "-0" no texto
                let z = |x: f64| if x.abs() < 0.5 { 0. } else { x };
                s.conta = format!(
                    "{} de {}: N = {:.0} N, V = {:.0} N, T = {:.0} N·mm, M = {:.0} N·mm no centro do grupo ({:.0} mm de cordão); pior ponto {:.1} N/mm; {conta}; aproveitamento {:.1} %",
                    if ct.ponta.2 { "fim" } else { "início" },
                    pecas[solidos_da(&pecas, ct.ponta)].nome,
                    z(s.n), z(s.v), z(s.t), z(s.m), ct.total, q, 100. * u
                );
                s.avisos.extend(ct.avisos.iter().cloned());
            }
        }
        if let Some(e) = s.espessura.filter(|e| *e < s.perna - 0.05 && s.aproveitamento.is_some()) {
            // a peça mais fina que a perna rasga antes da face do filete
            let u = s.q / (0.6 * e * op.fy / crate::st_verifica_aco::GAMA_A1);
            s.avisos.push(format!("a peça de {e:.2} mm é mais fina que a perna: contando só a espessura dela o aproveitamento é {:.1} %", 100. * u));
            if u > 1. {
                s.estado = Estado::Reprovada;
            }
        }
        if s.aproveitamento.is_some() && s.parede.as_ref().is_some_and(Parede::reprovada) {
            s.estado = Estado::Reprovada;
        }
        if let Some(f) = s.parede.as_ref().and_then(|p| p.falta.clone()) {
            s.avisos.push(format!("parede do tubo NÃO VERIFICADA: {f}"));
        }
        if s.aproveitamento.is_none() {
            s.estado = Estado::NaoVerificada(erros.first().cloned().unwrap_or_else(|| "sem caminho de carga claro até uma ponta de barra".into()));
        } else {
            s.avisos.extend(erros);
        }
        s.avisos.dedup();
        saida.push(s);
    }

    // 6. o comando de solda que não gerou cordão também aparece
    let faltam: Vec<Id> = doc
        .active_features()
        .filter(|(_, f)| matches!(f.kind, FeatureKind::StructWeld(_) | FeatureKind::StructLigacao(_)))
        .map(|(_, f)| f.id)
        .filter(|id| !cordoes.iter().any(|c| c.feature == *id))
        .collect();
    if !faltam.is_empty() {
        for id in faltam {
            let ligacao = matches!(doc.feature(id).map(|f| &f.kind), Some(FeatureKind::StructLigacao(_)));
            let msg = match avisos_dos_comandos.iter().find(|x| x.0 == id) {
                Some(x) => x.1.clone(),
                // ligação só parafusada não tem cordão para verificar
                None if ligacao => continue,
                None => "o comando não gerou cordão".into(),
            };
            saida.push(SoldaVerificada {
                feature: id,
                nome: doc.name_of(id),
                pecas: Default::default(),
                perna: 0.,
                comprimento: 0.,
                estado: Estado::NaoVerificada(format!("sem cordão: {msg}")),
                ponta: None,
                centro: [0.; 3],
                forca: [0.; 3],
                momento: [0.; 3],
                n: 0.,
                v: 0.,
                t: 0.,
                m: 0.,
                pior_ponto: [0.; 3],
                q: 0.,
                q_rd: 0.,
                aproveitamento: None,
                perna_necessaria: None,
                espessura: None,
                conta: String::new(),
                avisos: vec![],
                linhas: vec![],
                parede: None,
            });
        }
    }
    let ordem: BTreeMap<Id, usize> = doc.features.iter().enumerate().map(|(i, f)| (f.id, i)).collect();
    saida.sort_by_key(|s| ordem.get(&s.feature).copied().unwrap_or(usize::MAX));
    marcar("conta_por_cordao", t);
    saida
}

fn solidos_da(pecas: &[Peca], ponta: (Id, usize, bool)) -> usize {
    pecas.iter().position(|p| p.barra && (p.m.feature, p.m.index) == (ponta.0, ponta.1)).unwrap_or(0)
}

/// Resistência por milímetro de um filete de perna `perna`, com a garganta multiplicada por `k`.
fn filete(perna: f64, k: f64, op: &Opcoes) -> (f64, String) {
    let solda = crate::st_ligacoes::filete(perna * k, 1., op.fw, 1e9).0;
    let base = crate::st_ligacoes::filete(perna, 1., 1e9, op.fy).0;
    let r = solda.min(base);
    (r, format!("filete de {perna:.1} mm: metal da solda {solda:.0} N/mm (fw {:.0}), metal base {base:.0} N/mm (fy {:.0}) → {r:.0} N/mm", op.fw, op.fy))
}

fn distancia_ao_segmento(p: V3, a: V3, b: V3) -> f64 {
    let d = geo3d::sub(b, a);
    let l2 = geo3d::dot(d, d);
    let t = if l2 > 0. { (geo3d::dot(geo3d::sub(p, a), d) / l2).clamp(0., 1.) } else { 0. };
    geo3d::dist(p, soma(a, d, t))
}

/// Resumo de uma lista: verificadas, reprovadas e não verificadas.
pub fn contagem(v: &[SoldaVerificada]) -> (usize, usize, usize) {
    let n = |f: fn(&Estado) -> bool| v.iter().filter(|s| f(&s.estado)).count();
    (n(|e| *e == Estado::Verificada), n(|e| *e == Estado::Reprovada), n(|e| matches!(e, Estado::NaoVerificada(_))))
}

/// Uma célula por comando de solda: o maior aproveitamento, ou que falta verificar. Um cordão não
/// verificado prevalece, para não passar por conferido.
pub fn resumo_do_comando(v: &[SoldaVerificada], id: Id) -> String {
    let meus: Vec<&SoldaVerificada> = v.iter().filter(|s| s.feature == id).collect();
    if meus.is_empty() || meus.iter().any(|s| s.aproveitamento.is_none()) {
        return "não verificada".into();
    }
    let u = meus.iter().filter_map(|s| s.aproveitamento).fold(0., f64::max);
    let ruim = meus.iter().any(|s| s.estado == Estado::Reprovada);
    format!("{:.0} %{}", (100. * u).ceil(), if ruim { " (reprovada)" } else { "" })
}

/// Trecho do memorial: uma linha por cordão, com a conta e os avisos.
pub fn memorial(v: &[SoldaVerificada], op: &Opcoes) -> String {
    let (a, b, c) = contagem(v);
    let mut t = format!("Soldas de filete ({AVISO})\n{a} verificadas, {b} reprovadas, {c} NÃO VERIFICADAS; fw {:.0} MPa, fy {:.0} MPa. Método elástico: o cordão como linha, com os esforços do pórtico no centro do grupo. As cargas entram como foram digitadas, sem majorar.\n", op.fw, op.fy);
    for s in v {
        t += &format!("\n{} — {} × {}\n  filete {:.1} mm, {:.0} mm: {}\n", s.nome, s.pecas[0], s.pecas[1], s.perna, s.comprimento, s.estado.rotulo());
        match &s.estado {
            Estado::NaoVerificada(m) => t += &format!("  motivo: {m}\n"),
            _ => t += &format!("  {}\n  perna necessária: {:.1} mm\n", s.conta, s.perna_necessaria.unwrap_or(0.)),
        }
        if let Some(p) = &s.parede {
            if let Some(u) = p.aproveitamento {
                t += &format!("  parede do tubo: {:.1} % ({}){}\n  {}\n", 100. * u, p.manda, if p.reprovada() { " REPROVADA" } else { "" }, p.conta);
            }
        }
        s.avisos.iter().for_each(|x| t += &format!("  aviso: {x}\n"));
    }
    t
}
