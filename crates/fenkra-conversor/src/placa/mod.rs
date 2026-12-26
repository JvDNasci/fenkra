// SPDX-License-Identifier: LGPL-2.1-or-later
//! Placa eletrônica (B142, ADR 0138). O programa de placas manda o contorno, os furos e uma lista de
//! componentes; aqui a placa vira uma extrusão editável, com a espessura num parâmetro, e cada componente
//! um bloco com o contorno e a altura que a biblioteca dele declara.
//!
//! O que falta não é inventado: componente sem medida na biblioteca fica de fora e vai contado para o
//! relatório, e o furo de via também, porque é elétrico, não de montagem. Placa em STEP segue o caminho
//! comum do STEP.

mod idf;
mod idx;

use crate::dxf::{escalada, no_sketch, Pontos};
use crate::{Capacidades, ErroConv, Formato, InstanciaNeutra, ModeloNeutro, OpcoesExportar, OpcoesImportar, ProdutoNeutro, Provedor};
use fenkra_core::sketch::SketchData;
use fenkra_core::{BoolOp, Document, Extent, Extrude, FeatureKind, OriginPlane, PlaneRef, Sketch, Unit};
use fenkra_dxf::{arco_do_bojo, Entidade, Vertice};
use fenkra_kernel::{ModeloXde, Shape};
use std::collections::BTreeMap;
use std::path::Path;

pub(crate) use idf::parece as parece_idf;
pub(crate) use idx::raiz_e_idx;

type P2 = [f64; 2];

/// Furos de montagem numa placa. Acima disto o esboço fica pesado demais para editar.
const LIMITE_FUROS: usize = 5000;
/// Vértices somados de um contorno e dos recortes dele.
const LIMITE_VERTICES: usize = 20_000;
/// Posições de componente.
const LIMITE_LUGARES: usize = 50_000;
/// Folga mínima entre um furo e a borda ou outro furo, em mm: encostado, o contorno não fecha uma região.
const FOLGA: f64 = 1e-3;
/// Verde de máscara de solda, só para a placa se destacar dos componentes.
const COR_PLACA: [f32; 4] = [0.12, 0.42, 0.22, 1.];
const COR_COMPONENTE: [f32; 4] = [0.35, 0.36, 0.38, 1.];

/// O que uma placa pode deixar de fora, para o relatório. A tela traduz cada termo.
pub const ITENS_FORA: &[&str] = &[
    FURO_VIA,
    FURO_RUIM,
    SEM_BIBLIOTECA,
    SEM_ALTURA,
    NAO_COLOCADO,
    AREA,
];
pub(crate) const FURO_VIA: &str = "furo de via";
pub(crate) const FURO_RUIM: &str = "furo fora da placa, repetido ou encostado em outro contorno";
pub(crate) const SEM_BIBLIOTECA: &str = "componente sem medidas na biblioteca";
pub(crate) const SEM_ALTURA: &str = "componente sem altura ou sem contorno";
pub(crate) const NAO_COLOCADO: &str = "componente ainda não colocado na placa";
pub(crate) const AREA: &str = "área de restrição, nota ou trilha";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Furo {
    pub centro: P2,
    pub raio: f64,
}

/// Forma de um componente: o contorno extrudado pela altura.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Pacote {
    pub nome: String,
    pub contorno: Entidade,
    pub altura: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Lugar {
    pub nome: String,
    pub pacote: usize,
    pub pos: P2,
    /// giro anti-horário visto do lado em que o componente está, em graus
    pub giro: f64,
    pub embaixo: bool,
    /// distância entre a face da placa e o componente
    pub afastado: f64,
}

/// Placa lida, em milímetros.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Placa {
    pub nome: String,
    pub espessura: f64,
    /// o primeiro é a borda; os outros são recortes
    pub contornos: Vec<Entidade>,
    pub furos: Vec<Furo>,
    pub pacotes: Vec<Pacote>,
    pub lugares: Vec<Lugar>,
    /// unidade que o arquivo declara
    pub unidade: String,
    pub versao: String,
    pub ignorados: BTreeMap<&'static str, usize>,
}

fn distancia(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Fecha uma lista de vértices. Ponto final repetido some, e menos de dois lados não é contorno.
pub(crate) fn fechar(mut v: Vec<Vertice>) -> Option<Entidade> {
    if v.len() > 1 && distancia(v[0].p, v[v.len() - 1].p) < 1e-6 {
        v.pop();
    }
    let curvo = v.iter().any(|q| q.bojo != 0.);
    (v.len() >= if curvo { 2 } else { 3 }).then_some(Entidade::Polilinha { vertices: v, fechada: true })
}

/// Contorno em segmentos de reta, para as contas de distância. Arco em passos de até 5 graus.
fn amostrado(e: &Entidade) -> Vec<P2> {
    let arco = |c: P2, r: f64, ini: f64, vao: f64| {
        let n = (vao.abs() / 5f64.to_radians()).ceil().clamp(1., 72.) as usize;
        (0..n).map(move |i| {
            let a = ini + vao * i as f64 / n as f64;
            [c[0] + r * a.cos(), c[1] + r * a.sin()]
        })
    };
    match e {
        Entidade::Circulo { centro, raio } => arco(*centro, *raio, 0., std::f64::consts::TAU).collect(),
        Entidade::Polilinha { vertices, .. } => {
            let n = vertices.len();
            let mut v = Vec::with_capacity(n);
            for i in 0..n {
                let (a, b) = (vertices[i], vertices[(i + 1) % n]);
                match arco_do_bojo(a.p, b.p, a.bojo) {
                    Some((c, r, _)) => v.extend(arco(c, r, (a.p[1] - c[1]).atan2(a.p[0] - c[0]), 4. * a.bojo.atan())),
                    None => v.push(a.p),
                }
            }
            v
        }
        _ => vec![],
    }
}

fn dentro(l: &[P2], p: P2) -> bool {
    let mut d = false;
    for i in 0..l.len() {
        let (a, b) = (l[i], l[(i + 1) % l.len()]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            d = !d;
        }
    }
    d
}

fn ate_a_borda(l: &[P2], p: P2) -> f64 {
    let mut menor = f64::MAX;
    for i in 0..l.len() {
        let (a, b) = (l[i], l[(i + 1) % l.len()]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let q = dx * dx + dy * dy;
        let t = if q > 0. { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / q).clamp(0., 1.) } else { 0. };
        menor = menor.min(distancia(p, [a[0] + t * dx, a[1] + t * dy]));
    }
    menor
}

fn extrudado(nome: &str, esboco: &str, curvas: &[Entidade], altura: f64, parametro: Option<&str>) -> Result<Document, ErroConv> {
    let mut d = Document::new(nome);
    let mut sk = SketchData::default();
    let mut pts = Pontos::novo(1e-6);
    {
        let mut al = || d.alloc();
        for c in curvas {
            no_sketch(&mut sk, &mut al, &mut pts, c);
        }
    }
    let id = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data: sk }));
    if let Some(f) = d.features.iter_mut().find(|f| f.id == id) {
        f.name = esboco.into();
    }
    // a conversão de milésimo para milímetro deixa 1,5999999999: a pessoa vai ler e editar este número
    let medida = format!("{}", (altura * 1e6).round() / 1e6);
    let extensao = match parametro {
        Some(p) => {
            d.add_param(p, &medida, Unit::Comprimento).map_err(|e| ErroConv::Leitura(e.to_string()))?;
            p.to_string()
        }
        None => medida,
    };
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: id, op: BoolOp::Add, extent: Extent::Blind(extensao), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
    Ok(d)
}

impl Placa {
    pub(crate) fn ler(formato: Formato, caminho: &Path, bytes: &[u8]) -> Result<Placa, ErroConv> {
        let mut p = if formato == Formato::Idx { idx::ler(bytes)? } else { idf::ler(caminho, bytes)? };
        if p.nome.trim().is_empty() {
            p.nome = caminho.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Placa".into());
        }
        p.conferir(formato)?;
        Ok(p)
    }

    pub(crate) fn ignorar(&mut self, oque: &'static str, n: usize) {
        if n > 0 {
            *self.ignorados.entry(oque).or_default() += n;
        }
    }

    /// Recusa o que não dá para montar e separa os furos que estragariam o contorno.
    fn conferir(&mut self, formato: Formato) -> Result<(), ErroConv> {
        let ruim = |m: String| ErroConv::Leitura(format!("{}: {m}", formato.nome()));
        if self.contornos.is_empty() {
            return Err(ruim("o arquivo não traz o contorno da placa".into()));
        }
        if !(self.espessura.is_finite() && self.espessura > 0.) {
            return Err(ruim("a espessura da placa falta ou não é positiva: confira a pilha de camadas no programa da placa e exporte de novo".into()));
        }
        let vertices: usize = self.contornos.iter().map(|c| if let Entidade::Polilinha { vertices, .. } = c { vertices.len() } else { 1 }).sum();
        for (n, limite, oque) in [(vertices, LIMITE_VERTICES, "vértices no contorno"), (self.furos.len(), LIMITE_FUROS, "furos"), (self.lugares.len(), LIMITE_LUGARES, "componentes")] {
            if n > limite {
                return Err(ruim(format!("a placa tem {n} {oque} e o limite é {limite}: exporte só os de montagem")));
            }
        }
        let lacos: Vec<Vec<P2>> = self.contornos.iter().map(amostrado).collect();
        let mut bons: Vec<Furo> = Vec::with_capacity(self.furos.len());
        let total = self.furos.len();
        for f in std::mem::take(&mut self.furos) {
            let cabe = f.raio > 0. && dentro(&lacos[0], f.centro) && lacos[1..].iter().all(|l| !dentro(l, f.centro)) && lacos.iter().all(|l| ate_a_borda(l, f.centro) > f.raio + FOLGA) && bons.iter().all(|b| distancia(b.centro, f.centro) > b.raio + f.raio + FOLGA);
            if cabe {
                bons.push(f);
            }
        }
        self.ignorar(FURO_RUIM, total - bons.len());
        self.furos = bons;
        Ok(())
    }

    pub(crate) fn escalar(&mut self, k: f64) {
        self.espessura *= k;
        self.contornos.iter_mut().for_each(|c| *c = escalada(c, k));
        for f in &mut self.furos {
            (f.centro, f.raio) = (f.centro.map(|v| v * k), f.raio * k);
        }
        for p in &mut self.pacotes {
            (p.contorno, p.altura) = (escalada(&p.contorno, k), p.altura * k);
        }
        for l in &mut self.lugares {
            (l.pos, l.afastado) = (l.pos.map(|v| v * k), l.afastado * k);
        }
    }

    /// A placa como peça editável: um esboço com a borda, os recortes e os furos, e uma extrusão.
    pub(crate) fn documento(&self) -> Result<Document, ErroConv> {
        let mut curvas = self.contornos.clone();
        curvas.extend(self.furos.iter().map(|f| Entidade::Circulo { centro: f.centro, raio: f.raio }));
        let mut d = extrudado(&self.nome, "Contorno da placa", &curvas, self.espessura, Some("espessura"))?;
        if let Some(c) = d.collectors.first_mut() {
            c.name.clone_from(&self.nome);
            c.color = [COR_PLACA[0], COR_PLACA[1], COR_PLACA[2]].map(|v| (v * 255.).round() as u8);
        }
        Ok(d)
    }

    fn matriz(&self, l: &Lugar) -> [f64; 12] {
        let (s, c) = l.giro.to_radians().sin_cos();
        // 90 graus exatos sem ruído de 1e-17
        let limpo = |v: f64| if (v - v.round()).abs() < 1e-12 { v.round() } else { v };
        let (s, c) = (limpo(s), limpo(c));
        if l.embaixo {
            [-c, s, 0., l.pos[0], s, c, 0., l.pos[1], 0., 0., -1., -l.afastado]
        } else {
            [c, -s, 0., l.pos[0], s, c, 0., l.pos[1], 0., 0., 1., self.espessura + l.afastado]
        }
    }

    /// Produtos e posições: a placa, um produto por pacote usado e o conjunto.
    pub(crate) fn modelo(&self, formato: Formato) -> Result<ModeloNeutro, ErroConv> {
        let forma = |d: &Document| fenkra_solidos::final_shape(d).filter(Shape::is_solid);
        let placa = forma(&self.documento()?).ok_or_else(|| ErroConv::Leitura(format!("{}: o contorno da placa não fecha uma chapa. Confira se a borda se cruza ou tem um vão", formato.nome())))?;
        let mut produtos = vec![ProdutoNeutro { nome: self.nome.clone(), forma: Some(placa), cor: Some(COR_PLACA), ..Default::default() }];
        let mut filhos = vec![InstanciaNeutra { produto: 0, nome: self.nome.clone(), local: fenkra_kernel::IDENTIDADE, cor: None }];
        let mut fora = 0;
        let mut feitos: BTreeMap<usize, Option<usize>> = BTreeMap::new();
        for l in &self.lugares {
            let produto = match feitos.get(&l.pacote) {
                Some(p) => *p,
                None => {
                    let q = &self.pacotes[l.pacote];
                    let f = forma(&extrudado(&q.nome, "Contorno do componente", std::slice::from_ref(&q.contorno), q.altura, None)?);
                    let i = f.map(|f| {
                        produtos.push(ProdutoNeutro { nome: q.nome.clone(), forma: Some(f), cor: Some(COR_COMPONENTE), ..Default::default() });
                        produtos.len() - 1
                    });
                    feitos.insert(l.pacote, i);
                    i
                }
            };
            match produto {
                Some(produto) => filhos.push(InstanciaNeutra { produto, nome: l.nome.clone(), local: self.matriz(l), cor: None }),
                None => fora += 1,
            }
        }
        let mut raiz = 0;
        if filhos.len() > 1 {
            produtos.push(ProdutoNeutro { nome: self.nome.clone(), filhos, ..Default::default() });
            raiz = produtos.len() - 1;
        }
        let mut itens = self.ignorados.clone();
        if fora > 0 {
            *itens.entry(SEM_ALTURA).or_default() += fora;
        }
        let ignoradas = itens.iter().map(|(oque, n)| format!("{oque}\t{n}")).collect();
        let xde = ModeloXde { produtos, raizes: vec![raiz], unidades: self.unidade.clone(), esquema: self.versao.clone(), ignoradas, ..Default::default() };
        Ok(ModeloNeutro { formato, xde })
    }
}

/// Lê placa eletrônica. A gravação não existe: a placa nasce no programa eletrônico.
pub struct ProvedorPlaca;

impl Provedor for ProvedorPlaca {
    fn id(&self) -> &'static str {
        "Fenkra"
    }

    fn formatos(&self) -> &'static [Formato] {
        &[Formato::Idf, Formato::Idx]
    }

    fn capacidades(&self, _: Formato) -> Capacidades {
        Capacidades { ler: true, exata: true, montagem: true, unidade: true, ..Default::default() }
    }

    fn ler(&self, formato: Formato, caminho: &Path, _: &OpcoesImportar) -> Result<ModeloNeutro, ErroConv> {
        Placa::ler(formato, caminho, &crate::importar::ler_arquivo(caminho)?)?.modelo(formato)
    }

    fn gravar(&self, formato: Formato, _: &ModeloNeutro, _: &Path, _: &OpcoesExportar) -> Result<(), ErroConv> {
        Err(ErroConv::Gravacao(format!("o Fenkra lê {} mas não grava: exporte a placa pelo programa eletrônico, ou use STEP", formato.nome())))
    }
}

/// Lê a placa de amostra, em polegadas ou milésimos, e mede o que voltou: 100 x 60 x 1,6 mm com um furo
/// e um componente em cima e outro embaixo.
pub(crate) fn sondar(formato: Formato, pasta: &Path) -> Result<Capacidades, ErroConv> {
    let caminho = pasta.join(format!("placa.{}", formato.extensoes()[0]));
    let texto = if formato == Formato::Idx {
        idx::AMOSTRA
    } else {
        std::fs::write(caminho.with_extension("emp"), idf::AMOSTRA_BIBLIOTECA).map_err(|e| ErroConv::Gravacao(e.to_string()))?;
        idf::AMOSTRA
    };
    std::fs::write(&caminho, texto).map_err(|e| ErroConv::Gravacao(e.to_string()))?;
    let m = ProvedorPlaca.ler(formato, &caminho, &OpcoesImportar::default())?;
    let placa = m.xde.produtos.first().and_then(|p| p.forma.as_ref());
    let largura = placa.and_then(|f| f.bbox()).map(|(a, b)| b[0] - a[0]).unwrap_or(0.);
    Ok(Capacidades {
        ler: true,
        // seis lados e um cilindro
        exata: placa.is_some_and(|f| f.face_count() == 7),
        montagem: m.ocorrencias().len() == 3,
        unidade: !m.xde.unidades.is_empty() && (largura - 100.).abs() < 1e-3,
        ..Default::default()
    })
}
