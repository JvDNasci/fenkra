// SPDX-License-Identifier: LGPL-2.1-or-later
//! B628: o plano geométrico de uma ligação, sem booleanas. A partir das seções dos membros saem as
//! chapas, os furos, os parafusos (com o comprimento pela pega), os cordões e o pré-dimensionamento
//! pela NBR 8800 (funções de `st_ligacoes`). `ligacoes` executa o plano no kernel.

use super::*;
use crate::biblioteca;
use crate::st_ligacoes as calc;

/// Uma chapa (prisma) ou um cilindro (tubo da dobradiça, pino, chumbador) do plano.
#[derive(Clone, Debug)]
pub enum Forma {
    Prisma { pts: Vec<V3>, v: V3 },
    Tubo { base: V3, eixo: V3, d: f64, d_int: f64, comp: f64 },
}

/// Furo: cilindro de diâmetro `d` a partir de `p`, no sentido `eixo`, com comprimento `comp`.
#[derive(Clone, Copy, Debug)]
pub struct Furo {
    pub p: V3,
    pub eixo: V3,
    pub d: f64,
    pub comp: f64,
}

#[derive(Clone, Debug)]
pub struct Peca {
    pub nome: String,
    /// várias formas unidas numa peça só (folha com os canudos)
    pub formas: Vec<Forma>,
    pub furos: Vec<Furo>,
    /// pino e chumbador contam como fixador nas listas
    pub fixador: bool,
}

/// Parafuso + 2 arruelas + porca: `pos` é a face da chapa do lado da cabeça, `eixo` aponta para a
/// cabeça e `pega` é a soma das espessuras apertadas (inclui o vão de um tubo atravessado).
#[derive(Clone, Debug)]
pub struct Aperto {
    pub pos: V3,
    pub eixo: V3,
    pub pega: f64,
    pub tamanho: String,
    pub familia: &'static str,
    pub comprimento: f64,
}

/// Chumbador: barra rosqueada com arruela e porca sobre a chapa. `pos` é a face de cima da chapa.
#[derive(Clone, Debug)]
pub struct Chumbador {
    pub pos: V3,
    /// para o lado da porca
    pub eixo: V3,
    pub tamanho: String,
    pub comprimento: f64,
    pub saliencia: f64,
}

#[derive(Clone, Debug)]
pub struct Cordao {
    pub pts: Vec<V3>,
    pub ua: Vec<V3>,
    pub ub: Vec<V3>,
    pub perna: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Plano {
    pub pecas: Vec<Peca>,
    pub apertos: Vec<Aperto>,
    pub chumbadores: Vec<Chumbador>,
    /// furos nos membros: (comando, trecho, furo)
    pub furos: Vec<(Id, usize, Furo)>,
    pub cordoes: Vec<Cordao>,
    pub avisos: Vec<String>,
    /// memória de cálculo (só quando há esforço)
    pub contas: Vec<String>,
    /// maior razão solicitação/resistência
    pub utilizacao: Option<f64>,
    /// linhas do que foi adotado, para o painel
    pub adotado: Vec<String>,
    /// esforço que as contas desta ligação não cobrem: ela não pode sair como verificada
    pub nao_coberto: Option<String>,
    /// placa de base: tração e cortante no chumbador mais carregado (N)
    pub por_chumbador: Option<(f64, f64)>,
}

/// Seção e ponta de um membro, como o plano usa.
#[derive(Clone)]
pub(super) struct Ponta {
    pub g: MemberGeom,
    pub kind: SectionKind,
    /// espessura de alma (ou parede) e de mesa
    pub tw: f64,
    pub tf: f64,
    pub fim: bool,
}

impl Ponta {
    /// ponto da linha guia na ponta escolhida, com o prolongamento explícito
    pub fn guia(&self) -> V3 {
        if self.fim {
            geo3d::add(self.g.end, geo3d::mul(self.g.z, self.g.ext.1))
        } else {
            geo3d::sub(self.g.start, geo3d::mul(self.g.z, self.g.ext.0))
        }
    }
    /// para fora do membro
    pub fn fora(&self) -> V3 {
        geo3d::mul(self.g.z, if self.fim { 1. } else { -1. })
    }
    /// centro da caixa da seção que passa pelo ponto `p` da linha guia
    pub fn centro_em(&self, p: V3) -> V3 {
        geo3d::sub(geo3d::sub(p, geo3d::mul(self.g.x, self.g.shift[0])), geo3d::mul(self.g.y, self.g.shift[1]))
    }
    pub fn centro(&self) -> V3 {
        self.centro_em(self.guia())
    }
    pub(super) fn tubular(&self) -> bool {
        matches!(self.kind, SectionKind::TuboQuadrado | SectionKind::TuboRetangular | SectionKind::TuboRedondo)
    }
    fn lacos(&self) -> Vec<Vec<[f64; 2]>> {
        loops_points(&self.g.loops)
    }
    /// contorno de fora (o laço de maior área)
    pub fn contorno(&self) -> Vec<[f64; 2]> {
        let area = |p: &Vec<[f64; 2]>| (0..p.len()).map(|i| p[i][0] * p[(i + 1) % p.len()][1] - p[(i + 1) % p.len()][0] * p[i][1]).sum::<f64>().abs();
        let mut p = self.lacos().into_iter().max_by(|a, b| area(a).total_cmp(&area(b))).unwrap_or_default();
        p.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6);
        if p.len() > 1 && (p[0][0] - p[p.len() - 1][0]).hypot(p[0][1] - p[p.len() - 1][1]) < 1e-6 {
            p.pop();
        }
        p
    }
    /// trechos de material ao longo da reta `p0 + t·d` (coordenadas da seção, t ≥ 0)
    pub fn material(&self, p0: [f64; 2], d: [f64; 2]) -> Vec<(f64, f64)> {
        let mut ts = vec![];
        for l in self.lacos() {
            for i in 0..l.len() {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                let e = [b[0] - a[0], b[1] - a[1]];
                let den = d[0] * e[1] - d[1] * e[0];
                if den.abs() < 1e-12 {
                    continue;
                }
                let w = [a[0] - p0[0], a[1] - p0[1]];
                let t = (w[0] * e[1] - w[1] * e[0]) / den;
                let s = (w[0] * d[1] - w[1] * d[0]) / den;
                if s >= 0. && s < 1. && t >= -1e-9 {
                    ts.push(t);
                }
            }
        }
        ts.sort_by(f64::total_cmp);
        ts.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        // número ímpar de cruzamentos: a reta já começa dentro do material
        if ts.len() % 2 == 1 {
            ts.insert(0, 0.);
        }
        ts.chunks_exact(2).map(|c| (c[0], c[1])).collect()
    }
    /// quanto a seção vai do centro no sentido `d` (unitário do mundo)
    pub fn alcance(&self, d: V3) -> f64 {
        let (dx, dy) = (geo3d::dot(d, self.g.x), geo3d::dot(d, self.g.y));
        self.lacos().iter().flatten().map(|p| dx * p[0] + dy * p[1]).fold(f64::MIN, f64::max)
    }
    pub fn mundo(&self, c: V3, u: f64, v: f64) -> V3 {
        geo3d::add(geo3d::add(c, geo3d::mul(self.g.x, u)), geo3d::mul(self.g.y, v))
    }
}

fn soma(p: V3, termos: &[(V3, f64)]) -> V3 {
    termos.iter().fold(p, |p, (d, k)| geo3d::add(p, geo3d::mul(*d, *k)))
}

/// Retângulo `w × h` centrado em `c`, nos eixos `x`, `y`.
fn ret(c: V3, x: V3, y: V3, w: f64, h: f64) -> Vec<V3> {
    [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)].iter().map(|(a, b)| soma(c, &[(x, a * w), (y, b * h)])).collect()
}

fn chapa(nome: &str, pts: Vec<V3>, v: V3, furos: Vec<Furo>) -> Peca {
    Peca { nome: nome.into(), formas: vec![Forma::Prisma { pts, v }], furos, fixador: false }
}

/// Espessuras comerciais de chapa (mm).
const CHAPAS: [f64; 11] = [4.75, 6.3, 8., 9.5, 12.5, 16., 19., 22.4, 25., 31.5, 37.5];

fn chapa_comercial(min: f64) -> f64 {
    CHAPAS.iter().copied().find(|t| *t >= min - 1e-9).unwrap_or(min.ceil())
}

/// Perna mínima do filete pela peça mais fina. Faixas conferidas em fonte (B631, `procedencia.md`).
pub fn perna_minima(t: f64) -> f64 {
    if t <= 6.35 {
        3.
    } else if t <= 12.5 {
        5.
    } else if t <= 19. {
        6.
    } else {
        8.
    }
}

fn cima(v: f64, passo: f64) -> f64 {
    (v / passo - 1e-9).ceil() * passo
}

/// Medidas do conjunto parafuso, porca e arruela de um tamanho.
#[derive(Clone, Copy, Debug)]
pub struct Medidas {
    pub d: f64,
    pub rosca: f64,
    pub porca: f64,
    pub arruela_h: f64,
    pub arruela_d: f64,
}

pub fn medidas(tamanho: &str) -> Result<Medidas, String> {
    let t = |fam: &str| biblioteca::tamanho(fam, tamanho).ok_or_else(|| format!("tamanho {tamanho} não existe na biblioteca ({fam}): use M8, M10, M12, M16, M20 ou M24"));
    let (p, n, a) = (t("iso4017")?, t("iso4032")?, t("iso7089")?);
    let v = |t: &biblioteca::Tamanho, c: &str| t.valor(c).ok_or_else(|| format!("{tamanho}: falta a cota {c} na biblioteca"));
    Ok(Medidas { d: p.diametro_nominal().ok_or("designação sem diâmetro")?, rosca: v(p, "P")?, porca: v(n, "m")?, arruela_h: v(a, "h")?, arruela_d: v(a, "d2")? })
}

/// Comprimento do parafuso: o primeiro da série com `L ≥ pega + 2 arruelas + porca + 2 passos`.
pub fn comprimento_do_parafuso(tamanho: &str, pega: f64) -> Result<(&'static str, f64), String> {
    let m = medidas(tamanho)?;
    let minimo = pega + 2. * m.arruela_h + m.porca + 2. * m.rosca;
    for familia in ["iso4017", "iso4014"] {
        let Some(f) = biblioteca::familia(familia) else { continue };
        let Some(t) = f.tamanho(tamanho) else { continue };
        if let Some(l) = f.comprimentos_de(t).into_iter().find(|l| *l >= minimo - 1e-9) {
            return Ok((familia, l));
        }
    }
    Err(format!("pega de {pega:.1} mm pede parafuso {tamanho} de {minimo:.1} mm, acima do catálogo: aumente o diâmetro ou solde"))
}

/// Dobradiças de exemplo: (nome, altura, folha, espessura, canudo, pino, furos por folha, parafuso).
/// Não são tabela de fabricante: são medidas editáveis para o desenho.
pub const DOBRADICAS: [(&str, f64, f64, f64, f64, f64, usize, &str); 4] = [
    ("Exemplo 75 x 60", 75., 30., 2.5, 10., 6., 2, "M5"),
    ("Exemplo 100 x 80", 100., 40., 3., 13., 8., 3, "M6"),
    ("Exemplo 150 x 100", 150., 50., 4., 17., 10., 3, "M8"),
    ("Exemplo 200 x 120", 200., 60., 5., 22., 12., 4, "M8"),
];

/// Campos já avaliados (`None` = sugerir).
struct Campos {
    t: Option<f64>,
    largura: Option<f64>,
    altura: Option<f64>,
    linhas: Option<usize>,
    colunas: Option<usize>,
    borda: Option<f64>,
    passo: Option<f64>,
    perna: Option<f64>,
    embutimento: Option<f64>,
    posicao: Option<f64>,
    n: f64,
    v: f64,
    m: f64,
}

fn campos(l: &Ligacao, vars: &Vars) -> Result<Campos, String> {
    let o = |s: &str, campo: &str| -> Result<Option<f64>, String> { if s.trim().is_empty() { Ok(None) } else { ev(s, vars, campo).map(Some) } };
    let pos = |s: &str, campo: &str| -> Result<Option<f64>, String> {
        match o(s, campo)? {
            Some(v) if v <= 0. => Err(format!("{campo} precisa ser maior que 0")),
            v => Ok(v),
        }
    };
    let qtd = |s: &str, campo: &str| -> Result<Option<usize>, String> {
        match o(s, campo)? {
            Some(v) if v < 1. || v > 50. || (v - v.round()).abs() > 1e-9 => Err(format!("{campo} precisa ser um inteiro de 1 a 50")),
            v => Ok(v.map(|v| v.round() as usize)),
        }
    };
    Ok(Campos {
        t: pos(&l.espessura, "espessura")?,
        largura: pos(&l.largura, "largura")?,
        altura: pos(&l.altura, "altura")?,
        linhas: qtd(&l.linhas, "parafusos na vertical")?,
        colunas: qtd(&l.colunas, "colunas de parafusos")?,
        borda: pos(&l.borda, "distância à borda")?,
        passo: pos(&l.passo, "distância entre furos")?,
        perna: pos(&l.perna, "perna do filete")?,
        embutimento: pos(&l.embutimento, "comprimento embutido")?,
        posicao: o(&l.posicao, "posição")?,
        n: o(&l.n, "força normal")?.unwrap_or(0.),
        v: o(&l.v, "força cortante")?.unwrap_or(0.),
        m: o(&l.m, "momento")?.unwrap_or(0.),
    })
}

/// Avisos de distância mínima (NBR 8800 6.3): centro à borda 1,25·d (borda laminada ou cortada a
/// maçarico; 1,75·d com serra ou tesoura) e entre centros 2,7·d. Fontes em `procedencia.md` (B135).
fn conferir_distancias(p: &mut Plano, d: f64, borda: f64, passo: Option<f64>) {
    if borda < 1.25 * d - 1e-9 {
        p.avisos.push(format!("distância do furo à borda de {borda:.1} mm, menor que 1,25·d = {:.1} mm", 1.25 * d));
    } else if borda < 1.75 * d - 1e-9 {
        p.avisos.push(format!("distância do furo à borda de {borda:.1} mm: só serve em borda laminada ou cortada a maçarico; com serra ou tesoura, pede 1,75·d = {:.1} mm", 1.75 * d));
    }
    if let Some(s) = passo {
        if s < 2.7 * d - 1e-9 {
            p.avisos.push(format!("distância entre furos de {s:.1} mm, menor que 2,7·d = {:.1} mm", 2.7 * d));
        }
    }
}

fn tamanho_ou(l: &Ligacao, sugerido: &str) -> String {
    if l.parafuso.trim().is_empty() {
        sugerido.to_string()
    } else {
        l.parafuso.trim().to_uppercase()
    }
}

fn pelo_porte(h: f64) -> &'static str {
    if h <= 120. {
        "M12"
    } else if h <= 200. {
        "M16"
    } else if h <= 350. {
        "M20"
    } else {
        "M24"
    }
}

/// Cordão em todo o contorno do perfil da ponta `q`, no plano de centro `c`; `subindo` é a direção
/// da perna sobre o membro.
fn contorno_soldado(q: &Ponta, c: V3, subindo: V3, perna: f64) -> Cordao {
    let mut p = q.contorno();
    // anti-horário: a normal de fora de cada trecho é (dy, −dx)
    let area: f64 = (0..p.len()).map(|i| p[i][0] * p[(i + 1) % p.len()][1] - p[(i + 1) % p.len()][0] * p[i][1]).sum();
    if area < 0. {
        p.reverse();
    }
    p.push(p[0]);
    let mut cordao = Cordao { pts: p.iter().map(|a| q.mundo(c, a[0], a[1])).collect(), ua: vec![], ub: vec![], perna };
    for w in p.windows(2) {
        let (dx, dy) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
        let n = dx.hypot(dy).max(1e-12);
        cordao.ua.push(geo3d::add(geo3d::mul(q.g.x, dy / n), geo3d::mul(q.g.y, -dx / n)));
        cordao.ub.push(subindo);
    }
    cordao
}

fn reta(a: V3, b: V3, ua: V3, ub: V3, perna: f64) -> Cordao {
    Cordao { pts: vec![a, b], ua: vec![ua], ub: vec![ub], perna }
}

fn comprimento_dos_cordoes(p: &Plano) -> f64 {
    p.cordoes.iter().flat_map(|c| c.pts.windows(2)).map(|w| geo3d::dist(w[0], w[1])).sum()
}

fn usar(p: &mut Plano, u: f64) {
    p.utilizacao = Some(p.utilizacao.map_or(u, |a| a.max(u)));
}

const PREDIM: &str = "Pré-dimensionamento (NBR 8800, parafuso classe 8.8, chapa fy 250 MPa): não substitui o projeto.";

impl Plano {
    fn apertar(&mut self, pos: V3, eixo: V3, pega: f64, tamanho: &str) -> Result<(), String> {
        let (familia, comprimento) = comprimento_do_parafuso(tamanho, pega)?;
        self.apertos.push(Aperto { pos, eixo, pega, tamanho: tamanho.into(), familia, comprimento });
        Ok(())
    }
}

/// Placa de base: chapa além da ponta do pilar, chumbadores fora da seção, solda em todo o contorno e
/// nervuras opcionais.
fn base(l: &Ligacao, c: &Campos, a: &Ponta) -> Result<Plano, String> {
    let mut p = Plano::default();
    let (h, b) = (a.g.h, a.g.w);
    let tam = tamanho_ou(l, if h <= 150. { "M16" } else if h <= 300. { "M20" } else { "M24" });
    let m = medidas(&tam)?;
    let borda = c.borda.unwrap_or(2. * m.d);
    let folga = borda + m.arruela_d / 2. + 8.;
    let w = c.largura.unwrap_or_else(|| cima(b + 2. * folga, 10.));
    let alt = c.altura.unwrap_or_else(|| cima(h + 2. * folga, 10.));
    let t = c.t.unwrap_or_else(|| chapa_comercial(0.8 * m.d));
    let (nl, nc) = (c.linhas.unwrap_or(2), c.colunas.unwrap_or(2));
    if nl < 2 || nc < 2 {
        return Err("a placa de base precisa de pelo menos 2 chumbadores em cada direção".into());
    }
    let (ex, ey) = (w / 2. - borda, alt / 2. - borda);
    if ex <= 0. || ey <= 0. {
        return Err("a distância à borda não cabe na placa".into());
    }
    let (fora, sobe) = (a.fora(), geo3d::mul(a.fora(), -1.));
    let centro = a.centro();
    let mut furos = vec![];
    let embutido = c.embutimento.unwrap_or(cima(20. * m.d, 10.));
    let saliencia = m.arruela_h + m.porca + 2. * m.rosca;
    let comprimento = cima(embutido + t + saliencia, 10.);
    for i in 0..nc {
        for j in 0..nl {
            // só no perímetro
            if i != 0 && i != nc - 1 && j != 0 && j != nl - 1 {
                continue;
            }
            let u = -ex + 2. * ex * i as f64 / (nc - 1) as f64;
            let v = -ey + 2. * ey * j as f64 / (nl - 1) as f64;
            if u.abs() - m.arruela_d / 2. < b / 2. && v.abs() - m.arruela_d / 2. < h / 2. {
                p.avisos.push("a arruela do chumbador entra na seção do pilar: aumente a placa".into());
            }
            let q = a.mundo(centro, u, v);
            furos.push(Furo { p: soma(q, &[(sobe, 1.)]), eixo: fora, d: m.d + 6., comp: t + 2. });
            p.chumbadores.push(Chumbador { pos: q, eixo: sobe, tamanho: tam.clone(), comprimento, saliencia });
        }
    }
    let passo = (2. * ex / (nc - 1) as f64).min(2. * ey / (nl - 1) as f64);
    conferir_distancias(&mut p, m.d, borda, Some(passo));
    p.pecas.push(chapa("Placa de base", ret(centro, a.g.x, a.g.y, w, alt), geo3d::mul(fora, t), furos));
    let fina = t.min(a.tf.max(a.tw));
    let perna = c.perna.unwrap_or_else(|| perna_minima(fina));
    avisar_perna(&mut p, perna, fina);
    p.cordoes.push(contorno_soldado(a, centro, sobe, perna));
    if l.nervuras {
        let tn = chapa_comercial(8.);
        for (dx, dy) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
            let Some(r) = a.material([0., 0.], [dx, dy]).last().map(|x| x.1) else { continue };
            let meia = if dx != 0. { w / 2. } else { alt / 2. };
            let vao = meia - 5. - r;
            if vao < 20. {
                continue;
            }
            let dir = geo3d::add(geo3d::mul(a.g.x, dx), geo3d::mul(a.g.y, dy));
            let lado = geo3d::add(geo3d::mul(a.g.x, -dy), geo3d::mul(a.g.y, dx));
            let pe = soma(centro, &[(dir, r)]);
            let alto = cima(1.5 * vao, 5.);
            let pts = vec![soma(pe, &[(lado, -tn / 2.)]), soma(pe, &[(lado, -tn / 2.), (dir, vao)]), soma(pe, &[(lado, -tn / 2.), (sobe, alto)])];
            p.pecas.push(chapa("Nervura", pts, geo3d::mul(lado, tn), vec![]));
            let pn = perna_minima(tn.min(fina));
            for s in [-1., 1.] {
                let o = soma(pe, &[(lado, s * tn / 2.)]);
                let ua = geo3d::mul(lado, s);
                p.cordoes.push(reta(o, soma(o, &[(dir, vao)]), ua, sobe, pn));
                p.cordoes.push(reta(o, soma(o, &[(sobe, alto)]), ua, dir, pn));
            }
        }
    }
    p.adotado.push(format!("Placa {w:.0} × {alt:.0} × {t} mm; {} chumbadores {tam} × {comprimento:.0} mm; filete {perna:.0} mm", p.chumbadores.len()));
    let mut tracao_no_chumbador = 0.;
    if c.n > 0. {
        let (nn, mm) = (c.n * 1e3, c.m.abs() * 1e6);
        let braco = alt / 2. - borda;
        if mm > 0. {
            match calc::chapa_de_base_com_momento(nn, mm, w, alt, b, h, braco, 25., 250.) {
                Some(r) => {
                    p.contas.push(r.conta.clone());
                    usar(&mut p, r.utilizacao_concreto);
                    usar(&mut p, r.espessura / t);
                    if r.tracao > 0. {
                        let rd = calc::tracao(m.d, 400., Some(250.));
                        let ft = r.tracao / nc as f64;
                        tracao_no_chumbador = ft;
                        p.contas.push(format!("chumbador {tam} (fub 400 MPa): Ft,Sd = {ft:.0} N, Ft,Rd = {rd:.0} N"));
                        usar(&mut p, ft / rd);
                    }
                }
                None => p.avisos.push("a placa é pequena demais para este momento: aumente largura ou altura".into()),
            }
        } else {
            let (tmin, u, conta) = calc::chapa_de_base(nn, w, alt, b, h, 25., 250.);
            p.contas.push(conta);
            usar(&mut p, u);
            usar(&mut p, tmin / t);
        }
    }
    if c.n < 0. || (c.n == 0. && c.m != 0.) {
        // arranque e momento sem compressão: os chumbadores levam tudo, pela reta das posições
        let total = p.chumbadores.len() as f64;
        let vs: Vec<f64> = p.chumbadores.iter().map(|x| geo3d::dot(geo3d::sub(x.pos, centro), a.g.y)).collect();
        let soma_v2: f64 = vs.iter().map(|v| v * v).sum();
        let maior = vs.iter().fold(0f64, |x, v| x.max(v.abs()));
        let ft = c.n.abs() * 1e3 / total + c.m.abs() * 1e6 * maior / soma_v2.max(1e-9);
        let rd = calc::tracao(m.d, 400., Some(250.));
        p.contas.push(format!("arranque sem compressão: chumbador {tam} (fub 400 MPa) Ft,Sd = {ft:.0} N, Ft,Rd = {rd:.0} N"));
        p.avisos.push("a flexão da chapa de base sob arranque não foi verificada".into());
        usar(&mut p, ft / rd);
        tracao_no_chumbador = ft;
    }
    let mut cortante_no_chumbador = 0.;
    if c.v != 0. {
        let fv = c.v.abs() * 1e3 / p.chumbadores.len() as f64;
        let rd = calc::Parafuso { d: m.d, fub: 400., rosca_no_plano: true, planos: 1 }.cisalhamento();
        p.contas.push(format!("cortante por chumbador {fv:.0} N, Fv,Rd = {rd:.0} N (atrito da chapa desprezado)"));
        usar(&mut p, fv / rd);
        cortante_no_chumbador = fv;
        if tracao_no_chumbador > 0. {
            let u = calc::interacao_tracao_cisalhamento(tracao_no_chumbador, calc::tracao(m.d, 400., Some(250.)), fv, rd);
            p.contas.push(format!("chumbador a tração e corte juntos: (Ft/Ft,Rd)² + (Fv/Fv,Rd)² = {u:.3}"));
            usar(&mut p, u.sqrt());
        }
    }
    p.por_chumbador = Some((tracao_no_chumbador, cortante_no_chumbador));
    Ok(p)
}

/// Normal da face do apoio voltada para a viga, ou `None` quando os dois estão alinhados.
pub(super) fn face_do_apoio(a: &Ponta, b: &Ponta) -> Option<Result<V3, String>> {
    let fora = a.fora();
    let along = geo3d::dot(fora, b.g.z);
    if along.abs() > 0.99 {
        return None;
    }
    let n = geo3d::unit(geo3d::mul(geo3d::sub(fora, geo3d::mul(b.g.z, along)), -1.));
    Some(match n {
        Some(n) if along.abs() < 0.05 && (geo3d::dot(n, b.g.x).abs() > 0.999 || geo3d::dot(n, b.g.y).abs() > 0.999) => Ok(n),
        _ => Err("o membro precisa chegar em esquadro numa face do apoio: gire a seção do apoio".into()),
    })
}

/// Onde o eixo da viga cruza a face do apoio (ou o meio do encontro de duas vigas alinhadas).
pub(super) fn encontro(a: &Ponta, b: &Ponta) -> Result<V3, String> {
    match face_do_apoio(a, b) {
        Some(n) => {
            let n = n?;
            let r = b.alcance(n);
            let e = a.guia();
            let cb = b.centro_em(b.g.start);
            let dist = geo3d::dot(geo3d::sub(a.centro(), cb), n) - r;
            Ok(soma(e, &[(a.fora(), dist)]))
        }
        None => Ok(geo3d::mul(geo3d::add(a.guia(), b.guia()), 0.5)),
    }
}

/// Espessura e largura útil da face do apoio de normal `n`: a mesa do I ou U, a alma entre as mesas,
/// ou a parede do tubo.
fn face_util(b: &Ponta, n: V3) -> (f64, f64) {
    let lado = geo3d::unit(fenkra_kernel::cross(b.g.z, n)).unwrap_or(b.g.x);
    let largura = b.alcance(lado) + b.alcance(geo3d::mul(lado, -1.));
    match b.kind {
        SectionKind::PerfilI | SectionKind::PerfilU if geo3d::dot(n, b.g.x).abs() > 0.999 => (b.tw, largura - 2. * b.tf),
        SectionKind::PerfilI | SectionKind::PerfilU => (b.tf, largura),
        _ => (b.tw, largura),
    }
}

/// Avisa quando a perna digitada fica abaixo da mínima para a peça mais fina da junta (`fina`).
fn avisar_perna(p: &mut Plano, perna: f64, fina: f64) {
    let min = perna_minima(fina);
    if perna < min - 1e-9 {
        p.avisos.push(format!("perna de {perna:.1} mm abaixo da mínima de {min:.0} mm para peça de {fina:.2} mm"));
    }
}

/// Espaço que a ligação pede entre a ponta da viga e o encontro (`None` = não apara).
pub(super) fn recuo_da_viga(l: &Ligacao, vars: &Vars, a: &Ponta, b: Option<&Ponta>) -> Result<Option<f64>, String> {
    Ok(match l.tipo {
        TipoLigacao::PlacaDeTopo if b.is_some() => Some(espessura_de_topo(l, &campos(l, vars)?, a)?),
        // a emenda de tubos é feita por placas de topo
        TipoLigacao::Emenda if b.is_some() && a.tubular() => Some(espessura_de_topo(l, &campos(l, vars)?, a)?),
        TipoLigacao::Cantoneira => Some(10.),
        _ => None,
    })
}

fn espessura_de_topo(l: &Ligacao, c: &Campos, a: &Ponta) -> Result<f64, String> {
    let m = medidas(&tamanho_ou(l, pelo_porte(a.g.h)))?;
    Ok(c.t.unwrap_or_else(|| chapa_comercial(0.75 * m.d)))
}

/// Quanto um parafuso atravessa no apoio, entrando pela face `n` em `ponto`.
fn material_no_furo(b: &Ponta, ponto: V3, n: V3) -> Result<f64, String> {
    // reta que entra pela face do apoio, no sentido −n, passando por `ponto`
    let cb = b.centro_em(b.g.start);
    let rel = geo3d::sub(ponto, cb);
    let lateral = geo3d::sub(geo3d::sub(rel, geo3d::mul(b.g.z, geo3d::dot(rel, b.g.z))), geo3d::mul(n, geo3d::dot(rel, n)));
    let fora = b.alcance(n) + 1.;
    let p0 = geo3d::add(lateral, geo3d::mul(n, fora));
    let d = geo3d::mul(n, -1.);
    let mat = b.material([geo3d::dot(p0, b.g.x), geo3d::dot(p0, b.g.y)], [geo3d::dot(d, b.g.x), geo3d::dot(d, b.g.y)]);
    let primeiro = mat.first().ok_or("o furo cai fora da face do apoio: reduza o afastamento entre colunas")?;
    if primeiro.0 > 1. + 1e-3 {
        return Err("o furo cai fora da face do apoio: reduza o afastamento entre colunas".into());
    }
    // tubo: o parafuso atravessa as duas paredes; perfil aberto: só a mesa
    let ultimo = if b.tubular() { mat[mat.len() - 1].1 } else { primeiro.1 };
    Ok(ultimo - 1.)
}

fn topo(l: &Ligacao, c: &Campos, a: &Ponta, b: &Ponta) -> Result<Plano, String> {
    let mut p = Plano::default();
    let (h, bf) = (a.g.h, a.g.w);
    let tam = tamanho_ou(l, pelo_porte(h));
    let m = medidas(&tam)?;
    let t = espessura_de_topo(l, c, a)?;
    let borda = c.borda.unwrap_or_else(|| cima(1.75 * m.d, 5.));
    let face = face_do_apoio(a, b).transpose()?;
    let meio = encontro(a, b)?;
    let fora = a.fora();
    let parafusada = l.fixacao == Fixacao::Parafusado;
    // tubo fechado: os parafusos ficam por fora, onde a porca e a chave entram
    let fechado = a.tubular();
    let parede = a.tf.max(a.tw);
    let perna = c.perna.unwrap_or_else(|| perna_minima(t.min(parede)));
    let (t_apoio, larg_apoio) = face.map_or((b.tf.max(b.tw), f64::INFINITY), |n| face_util(b, n));
    let perna_apoio = c.perna.unwrap_or_else(|| perna_minima(t.min(t_apoio)));
    // colunas simétricas em relação à alma (ou por fora do tubo)
    let livre = a.tw + m.arruela_d + 6.;
    let mut gabarito = if fechado { cima(bf + 2. * (perna + m.arruela_d / 2. + 2.), 5.) } else { cima(livre.max(bf - 2. * borda).min(livre.max(90.)), 5.) };
    if let Some(n) = face {
        if !fechado && !b.tubular() {
            gabarito = gabarito.max(cima(b.tw + m.arruela_d + 4., 5.));
        }
        let (_, larg) = face_util(b, n);
        if parafusada && !fechado && gabarito + 2. * borda > larg + 1e-6 {
            p.avisos.push(format!("a face do apoio ({larg:.0} mm) é estreita para as duas colunas"));
        }
    }
    let linhas = c.linhas.unwrap_or(if fechado { 2 } else { 4 });
    if linhas < 2 {
        return Err("a placa de topo precisa de pelo menos 2 parafusos por coluna".into());
    }
    let dentro = h / 2. - a.tf - (m.arruela_d / 2. + 3.);
    let pmin = 2.7 * m.d;
    let cabe = |n: usize| n < 2 || (dentro > 0. && 2. * dentro / (n - 1) as f64 >= pmin - 1e-9);
    let estendida = !fechado && !cabe(linhas);
    let ys: Vec<f64> = if fechado {
        // fora do tubo na largura, a altura fica livre: do meio da borda para cada lado
        let passo = c.passo.unwrap_or_else(|| (2. * (h / 2. - borda) / (linhas - 1) as f64).max(pmin));
        (0..linhas).map(|i| passo * (i as f64 - (linhas - 1) as f64 / 2.)).collect()
    } else if !estendida {
        let passo = c.passo.unwrap_or(2. * dentro / (linhas - 1) as f64);
        (0..linhas).map(|i| passo * (i as f64 - (linhas - 1) as f64 / 2.)).collect()
    } else {
        let fora_mesa = h / 2. + borda;
        let k = linhas.saturating_sub(2);
        let mut ys = vec![-fora_mesa];
        match k {
            0 => {}
            1 => ys.push(0.),
            _ => ys.extend((0..k).map(|i| -dentro + 2. * dentro / (k - 1) as f64 * i as f64)),
        }
        ys.push(fora_mesa);
        ys
    };
    // o que a placa precisa cobrir: o filete da viga e, parafusada, os furos com a borda mínima
    let minimo = if parafusada { (bf + 2. * perna).max(gabarito + 2.5 * m.d) } else { bf + 2. * perna };
    let sugerida = if fechado && !parafusada { bf + 2. * perna + 6. } else { (bf + 2. * perna_minima(t) + 6.).max(gabarito + 2. * borda) };
    let mut w = c.largura.unwrap_or_else(|| cima(sugerida, 5.));
    if parafusada && w < gabarito + m.d + 1.5 {
        return Err(format!("com largura de {w:.0} mm os furos ficam fora da placa: use pelo menos {:.0} mm", cima(gabarito + 2.5 * m.d, 1.)));
    }
    if face.is_some() {
        // soldada, o filete das bordas da placa corre por fora dela, sobre a face do apoio
        let filete = if parafusada { 0. } else { 2. * perna_apoio };
        let livre_na_face = larg_apoio - filete;
        if c.largura.is_none() && w > livre_na_face && livre_na_face >= minimo {
            w = livre_na_face.floor().max(minimo);
        }
        if w > livre_na_face + 1e-6 {
            let pede = cima(minimo + filete, 1.);
            if parafusada && fechado && gabarito + 2.5 * m.d > larg_apoio + 1e-6 {
                return Err(format!("os parafusos por fora do tubo pedem uma face de pelo menos {:.0} mm e a do apoio tem {larg_apoio:.0} mm: use um apoio mais largo ou solde a placa", cima(gabarito + 2.5 * m.d, 1.)));
            }
            p.avisos.push(format!("a placa de {w:.0} mm passa da face do apoio ({larg_apoio:.0} mm): cabe até {:.0} mm de largura; esta viga pede uma face de pelo menos {pede:.0} mm", livre_na_face.max(0.)));
        }
    }
    avisar_perna(&mut p, perna, t.min(parede));
    if face.is_some() && !parafusada {
        avisar_perna(&mut p, perna_apoio, t.min(t_apoio));
    }
    let alt = c.altura.unwrap_or_else(|| {
        let ymax = ys.iter().fold(0f64, |a, y| a.max(y.abs()));
        cima(if estendida { h + 4. * borda } else if fechado && parafusada { (h + 20.).max(2. * (ymax + borda)) } else { h + 20. }, 5.)
    });
    let ymax = ys.iter().fold(0f64, |a, y| a.max(y.abs()));
    let borda_real = (w / 2. - gabarito / 2.).min(alt / 2. - ymax);
    let pares = ys.windows(2).map(|y| y[1] - y[0]).fold(f64::MAX, f64::min);
    let xs = [-gabarito / 2., gabarito / 2.];
    if parafusada {
        conferir_distancias(&mut p, m.d, borda_real, Some(pares.min(gabarito)));
        if !fechado && gabarito / 2. - m.arruela_d / 2. < a.tw / 2. {
            p.avisos.push("a arruela encosta na alma da viga".into());
        }
    }
    let centro = a.centro_em(meio);
    let atras = geo3d::mul(fora, -1.);
    let (mut furos_a, mut furos_b) = (vec![], vec![]);
    // face da placa do lado da viga
    let face_a = soma(centro, &[(fora, -t)]);
    if parafusada {
        for y in &ys {
            for x in xs {
                let q = a.mundo(face_a, x, *y);
                furos_a.push(Furo { p: soma(q, &[(atras, 1.)]), eixo: fora, d: m.d + 1.5, comp: t + 2. });
                match face {
                    Some(n) => {
                        let na_face = a.mundo(centro, x, *y);
                        let atravessa = material_no_furo(b, na_face, n)?;
                        p.furos.push((l.b.unwrap().membro, l.b.unwrap().trecho as usize, Furo { p: soma(na_face, &[(atras, 0.5)]), eixo: fora, d: m.d + 1.5, comp: atravessa + 1. }));
                        p.apertar(q, atras, t + atravessa, &tam)?;
                    }
                    None => {
                        furos_b.push(Furo { p: soma(q, &[(fora, t - 1.)]), eixo: fora, d: m.d + 1.5, comp: t + 2. });
                        p.apertar(q, atras, 2. * t, &tam)?;
                    }
                }
            }
        }
    }
    p.pecas.push(chapa("Placa de topo", ret(face_a, a.g.x, a.g.y, w, alt), geo3d::mul(fora, t), furos_a));
    p.cordoes.push(contorno_soldado(a, face_a, atras, perna));
    if face.is_none() {
        p.pecas.push(chapa("Placa de topo", ret(centro, a.g.x, a.g.y, w, alt), geo3d::mul(fora, t), furos_b));
        let perna_b = c.perna.unwrap_or_else(|| perna_minima(t.min(b.tf.max(b.tw))));
        p.cordoes.push(contorno_soldado(b, b.centro_em(soma(meio, &[(fora, t)])), fora, perna_b));
    } else if !parafusada {
        let (x, y) = (a.g.x, a.g.y);
        for s in [-1., 1.] {
            let q = soma(centro, &[(x, s * w / 2.)]);
            p.cordoes.push(reta(soma(q, &[(y, -alt / 2.)]), soma(q, &[(y, alt / 2.)]), geo3d::mul(x, s), atras, perna_apoio));
        }
    }
    let n_par = p.apertos.len();
    p.adotado.push(if parafusada {
        format!("Placa {w:.0} × {alt:.0} × {t} mm; {n_par} parafusos {tam}; filete {perna:.0} mm")
    } else {
        if (perna_apoio - perna).abs() > 1e-9 {
            format!("Placa {w:.0} × {alt:.0} × {t} mm soldada; filete {perna:.0} mm na viga e {perna_apoio:.0} mm no apoio")
        } else {
            format!("Placa {w:.0} × {alt:.0} × {t} mm soldada; filete {perna:.0} mm")
        }
    });
    if parafusada && (c.v != 0. || c.n != 0. || c.m != 0.) {
        let pf = calc::Parafuso { d: m.d, fub: 800., rosca_no_plano: true, planos: 1 };
        let fv = c.v.abs() * 1e3 / n_par as f64;
        // esmaga a peça mais fina das duas: a placa ou a face do apoio
        let fina = face.map_or(t, |_| t.min(t_apoio));
        let fc_rd = calc::contato(m.d, fina, 400., calc::distancia_livre(m.d + 1.5, borda_real, Some(pares)));
        let fv_rd = pf.cisalhamento();
        // momento em torno da mesa comprimida; tração axial repartida por igual
        let y0 = -(h - a.tf) / 2.;
        let bracos: Vec<f64> = ys.iter().map(|y| y - y0).filter(|b| *b > 0.).collect();
        let soma2: f64 = bracos.iter().map(|b| 2. * b * b).sum();
        let maior = bracos.iter().fold(0f64, |a, b| a.max(*b));
        let ft = c.m.abs() * 1e6 * maior / soma2.max(1e-9) + c.n.max(0.) * 1e3 / n_par as f64;
        let ft_rd = calc::tracao(m.d, 800., None);
        p.contas.push(format!("parafuso {tam}: Fv,Sd = {fv:.0} N (Fv,Rd {fv_rd:.0} N, contato no furo {fc_rd:.0} N); Ft,Sd = {ft:.0} N (Ft,Rd {ft_rd:.0} N)"));
        // a interação é do parafuso; o contato no furo é outro limite e não soma com a tração
        usar(&mut p, calc::interacao_tracao_cisalhamento(ft, ft_rd, fv, fv_rd).sqrt());
        usar(&mut p, fv / fc_rd);
    }
    Ok(p)
}

fn emenda(l: &Ligacao, c: &Campos, a: &Ponta, b: &Ponta) -> Result<Plano, String> {
    let mut p = Plano::default();
    if face_do_apoio(a, b).is_some() || geo3d::dist(a.guia(), b.guia()) > 60. {
        return Err("a emenda une duas vigas alinhadas, ponta com ponta".into());
    }
    // tubo fechado não recebe chapa por dentro: placas de topo nas duas pontas, parafusos por fora
    if a.tubular() {
        if !b.tubular() {
            return Err("a emenda de tubo liga dois tubos: escolha outro tubo alinhado".into());
        }
        return topo(l, c, a, b);
    }
    if !matches!(a.kind, SectionKind::PerfilI | SectionKind::PerfilU) {
        return Err("a emenda é para perfis I e U (chapas de alma e mesas) e para tubos (placas de topo): use a placa de topo".into());
    }
    if l.sem_alma && l.sem_mesas {
        return Err("ligue as chapas de alma, de mesas ou as duas".into());
    }
    let (h, bf, tw, tf) = (a.g.h, a.g.w, a.tw, a.tf);
    let tam = tamanho_ou(l, pelo_porte(h));
    let m = medidas(&tam)?;
    let borda = c.borda.unwrap_or_else(|| cima(1.75 * m.d, 5.));
    let passo = c.passo.unwrap_or_else(|| cima(3. * m.d, 5.));
    let meio = encontro(a, b)?;
    let vao = geo3d::dist(a.guia(), b.guia());
    let centro = a.centro_em(meio);
    let (x, y, z) = (a.g.x, a.g.y, a.fora());
    let nc = c.colunas.unwrap_or(1);
    let comp = vao + 2. * (2. * borda + (nc - 1) as f64 * passo);
    let zs: Vec<f64> = [-1., 1.].iter().flat_map(|s| (0..nc).map(move |i| s * (vao / 2. + borda + i as f64 * passo))).collect();
    let trecho = |s: f64| if s < 0. { (l.a.membro, l.a.trecho as usize) } else { l.b.map_or((l.a.membro, l.a.trecho as usize), |b| (b.membro, b.trecho as usize)) };
    // o perfil U tem a alma deslocada do centro da caixa
    let alma = if a.kind == SectionKind::PerfilU { -bf / 2. + tw / 2. } else { 0. };
    if !l.sem_alma {
        let t = c.t.unwrap_or_else(|| chapa_comercial(tw.max(6.3)));
        let util = h - 2. * tf - 10.;
        let nl = c.linhas.unwrap_or_else(|| if util < 2. * borda + passo { 1 } else { (((util - 2. * borda) / passo).floor() as usize + 1).clamp(2, 4) });
        let alt = c.altura.unwrap_or((nl - 1) as f64 * passo + 2. * borda);
        if alt > h - 2. * tf + 1e-6 {
            p.avisos.push(format!("a chapa de alma ({alt:.0} mm) não cabe entre as mesas ({:.0} mm)", h - 2. * tf));
        }
        conferir_distancias(&mut p, m.d, borda.min((alt - (nl - 1) as f64 * passo) / 2.), (nl > 1 || nc > 1).then_some(passo));
        let lados: &[f64] = if a.kind == SectionKind::PerfilU { &[1.] } else { &[-1., 1.] };
        let ys: Vec<f64> = (0..nl).map(|i| passo * (i as f64 - (nl - 1) as f64 / 2.)).collect();
        for s in lados {
            let face = alma + s * tw / 2.;
            let c0 = soma(centro, &[(x, face)]);
            let furos = ys.iter().flat_map(|yy| zs.iter().map(move |zz| (yy, zz))).map(|(yy, zz)| Furo { p: soma(c0, &[(y, *yy), (z, *zz), (x, -s * 1.)]), eixo: geo3d::mul(x, *s), d: m.d + 1.5, comp: t + 2. }).collect();
            p.pecas.push(chapa("Chapa de emenda da alma", ret(c0, z, y, comp, alt), geo3d::mul(x, s * t), furos));
        }
        let pilha = tw + t * lados.len() as f64;
        for yy in &ys {
            for zz in &zs {
                let cabeca = soma(centro, &[(x, alma + tw / 2. + t), (y, *yy), (z, *zz)]);
                p.apertar(cabeca, x, pilha, &tam)?;
                let (mm, tr) = trecho(*zz);
                p.furos.push((mm, tr, Furo { p: soma(centro, &[(x, alma - tw / 2. - 0.5), (y, *yy), (z, *zz)]), eixo: x, d: m.d + 1.5, comp: tw + 1. }));
            }
        }
        p.adotado.push(format!("Alma: {} chapa(s) {comp:.0} × {alt:.0} × {t} mm; {} parafusos {tam}", lados.len(), ys.len() * zs.len()));
        if c.v != 0. || (l.sem_mesas && c.n != 0.) {
            // metade do cortante excêntrico: do centro da junta ao centro do grupo de um lado
            let e = vao / 2. + borda + (nc - 1) as f64 * passo / 2.;
            let zg = vao / 2. + borda;
            let pos: Vec<[f64; 2]> = ys.iter().flat_map(|yy| (0..nc).map(move |i| [zg + i as f64 * passo, *yy])).collect();
            // sem chapas de mesa, a normal também passa pela alma
            let fx = if l.sem_mesas { c.n.abs() * 1e3 } else { 0. };
            let pf = calc::Parafuso { d: m.d, fub: 800., rosca_no_plano: true, planos: lados.len() as u32 };
            if let Some(g) = calc::grupo(&pos, pf, fx, -c.v.abs() * 1e3, [pos.iter().map(|q| q[0]).sum::<f64>() / pos.len() as f64 - e, 0.], calc::contato(m.d, tw.min(t * lados.len() as f64), 400., calc::distancia_livre(m.d + 1.5, borda, (nl > 1 || nc > 1).then_some(passo)))) {
                p.contas.push(g.conta.clone());
                usar(&mut p, g.utilizacao);
            }
        }
    }
    if !l.sem_mesas {
        let t = c.t.unwrap_or_else(|| chapa_comercial(tf.max(6.3)));
        let w = c.largura.unwrap_or(bf);
        let gabarito = (bf - 2. * borda).max(tw + m.arruela_d + 4.);
        if gabarito / 2. + m.d > bf / 2. - 1e-9 || (bf - gabarito) / 2. < 1.25 * m.d {
            p.avisos.push(format!("a mesa de {bf:.0} mm é estreita para parafuso {tam}: distância à borda de {:.1} mm", (bf - gabarito) / 2.));
        }
        for s in [-1., 1.] {
            let c0 = soma(centro, &[(y, s * h / 2.)]);
            let furos = [-gabarito / 2., gabarito / 2.].iter().flat_map(|xx| zs.iter().map(move |zz| (xx, zz))).map(|(xx, zz)| Furo { p: soma(c0, &[(x, *xx), (z, *zz), (y, -s * 1.)]), eixo: geo3d::mul(y, s), d: m.d + 1.5, comp: t + 2. }).collect();
            p.pecas.push(chapa("Chapa de emenda da mesa", ret(c0, z, x, comp, w), geo3d::mul(y, s * t), furos));
            for xx in [-gabarito / 2., gabarito / 2.] {
                for zz in &zs {
                    p.apertar(soma(c0, &[(y, s * t), (x, xx), (z, *zz)]), geo3d::mul(y, s), t + tf, &tam)?;
                    let (mm, tr) = trecho(*zz);
                    p.furos.push((mm, tr, Furo { p: soma(c0, &[(x, xx), (z, *zz), (y, s * 0.5)]), eixo: geo3d::mul(y, -s), d: m.d + 1.5, comp: tf + 1. }));
                }
            }
        }
        p.adotado.push(format!("Mesas: 2 chapas {comp:.0} × {w:.0} × {t} mm; {} parafusos {tam}", 4 * zs.len()));
        if c.m != 0. || c.n != 0. {
            let f = c.m.abs() * 1e6 / (h - tf) + c.n.abs() * 1e3 / 2.;
            let por = f / (2 * nc) as f64;
            let rd = calc::Parafuso { d: m.d, fub: 800., rosca_no_plano: true, planos: 1 }.cisalhamento().min(calc::contato(m.d, tf.min(t), 400., calc::distancia_livre(m.d + 1.5, borda, (nc > 1).then_some(passo))));
            p.contas.push(format!("mesa: força {f:.0} N em {} parafusos por lado: {por:.0} N contra {rd:.0} N", 2 * nc));
            usar(&mut p, por / rd);
        }
    }
    if l.sem_mesas && c.m.abs() > 1e-3 {
        p.nao_coberto = Some("emenda só pela alma não leva momento: ligue as chapas de mesa".into());
    }
    if l.sem_alma && c.v.abs() > 1e-3 {
        p.nao_coberto = Some("emenda só pelas mesas não leva cortante: ligue a chapa de alma".into());
    }
    Ok(p)
}

/// Cantoneira L 76 × 76 × 6,3 ligando a alma da viga à face do apoio.
fn cantoneira(l: &Ligacao, c: &Campos, a: &Ponta, b: &Ponta) -> Result<Plano, String> {
    let mut p = Plano::default();
    let n = face_do_apoio(a, b).ok_or("a cantoneira liga a ponta de uma viga à face de um apoio que cruza")??;
    if !matches!(a.kind, SectionKind::PerfilI | SectionKind::PerfilU) {
        return Err("a cantoneira se prende à alma: a viga precisa ser I ou U".into());
    }
    let tam = tamanho_ou(l, if a.g.h <= 200. { "M12" } else { "M16" });
    let m = medidas(&tam)?;
    let (aba, t) = (76.2, c.t.unwrap_or(6.35));
    let borda = c.borda.unwrap_or_else(|| cima(1.75 * m.d, 5.));
    let passo = c.passo.unwrap_or_else(|| cima(3. * m.d, 5.));
    let util = a.g.h - 2. * a.tf - 10.;
    let nl = c.linhas.unwrap_or_else(|| if util < 2. * borda + passo { 1 } else { (((util - 2. * borda) / passo).floor() as usize + 1).clamp(2, 3) });
    let alt = c.altura.unwrap_or((nl - 1) as f64 * passo + 2. * borda);
    if alt > a.g.h - 2. * a.tf + 1e-6 {
        p.avisos.push(format!("a cantoneira ({alt:.0} mm) não cabe entre as mesas da viga"));
    }
    let meio = encontro(a, b)?;
    let centro = a.centro_em(meio);
    let (x, y, z) = (a.g.x, a.g.y, n);
    let alma = if a.kind == SectionKind::PerfilU { -a.g.w / 2. + a.tw / 2. } else { 0. };
    let gab = 45.;
    let parafusada = l.fixacao == Fixacao::Parafusado;
    let lados: &[f64] = if a.kind == SectionKind::PerfilU { &[1.] } else { &[-1., 1.] };
    let ys: Vec<f64> = (0..nl).map(|i| passo * (i as f64 - (nl - 1) as f64 / 2.)).collect();
    let perna = c.perna.unwrap_or_else(|| perna_minima(t.min(a.tw)).min(t - 1.5));
    conferir_distancias(&mut p, m.d, borda, (nl > 1).then_some(passo));
    let (t_apoio, larg_apoio) = face_util(b, n);
    let perna_apoio = c.perna.unwrap_or_else(|| perna_minima(t.min(t_apoio)).min(t - 1.5));
    if !parafusada {
        avisar_perna(&mut p, perna, t.min(a.tw));
        avisar_perna(&mut p, perna_apoio, t.min(t_apoio));
    }
    // largura da face que as cantoneiras ocupam, medida a partir do eixo do apoio
    let lado = geo3d::unit(fenkra_kernel::cross(b.g.z, n)).unwrap_or(x);
    let deslocado = geo3d::dot(geo3d::sub(centro, b.centro_em(b.g.start)), lado);
    let filete = if parafusada { 0. } else { perna_apoio };
    let ocupa = lados.iter().map(|s| 2. * (deslocado + (alma + s * (a.tw / 2. + aba + filete)) * geo3d::dot(x, lado)).abs()).fold(0., f64::max);
    if ocupa > larg_apoio + 0.5 {
        p.avisos.push(format!("as cantoneiras{} pedem uma face de pelo menos {:.0} mm e a do apoio tem {larg_apoio:.0} mm: parte {} fica no ar; use um apoio mais largo ou a placa de topo", if parafusada { "" } else { " soldadas" }, cima(ocupa, 1.), if parafusada { "da cantoneira" } else { "do cordão" }));
    }
    for s in lados {
        let face = soma(centro, &[(x, alma + s * a.tw / 2.)]);
        // seção em L no plano (x, n), extrudada na altura
        let sec = [(0., 0.), (aba, 0.), (aba, t), (t, t), (t, aba), (0., aba)];
        let pts: Vec<V3> = sec.iter().map(|(u, v)| soma(face, &[(x, s * u), (z, *v), (y, -alt / 2.)])).collect();
        let mut furos = vec![];
        if parafusada {
            for yy in &ys {
                // aba contra o apoio (furo ao longo de n)
                let q = soma(face, &[(x, s * gab), (y, *yy)]);
                furos.push(Furo { p: soma(q, &[(z, -1.)]), eixo: z, d: m.d + 1.5, comp: t + 2. });
                let atravessa = material_no_furo(b, q, n)?;
                let sup = l.b.unwrap();
                p.furos.push((sup.membro, sup.trecho as usize, Furo { p: soma(q, &[(z, 0.5)]), eixo: geo3d::mul(z, -1.), d: m.d + 1.5, comp: atravessa + 1. }));
                p.apertar(soma(q, &[(z, t)]), z, t + atravessa, &tam)?;
                // aba na alma (furo ao longo de x)
                furos.push(Furo { p: soma(face, &[(z, gab), (y, *yy), (x, -s * 1.)]), eixo: geo3d::mul(x, *s), d: m.d + 1.5, comp: t + 2. });
            }
        } else {
            // a ponta da aba contra o apoio e a ponta da aba na alma, cada uma com a sua perna
            for (u, v, ua, ub, pn) in [(aba, 0., geo3d::mul(x, *s), z, perna_apoio), (0., aba, z, geo3d::mul(x, *s), perna)] {
                let q = soma(face, &[(x, s * u), (z, v)]);
                p.cordoes.push(reta(soma(q, &[(y, -alt / 2.)]), soma(q, &[(y, alt / 2.)]), ua, ub, pn));
            }
        }
        p.pecas.push(chapa("Cantoneira L 76x76x6,3", pts, geo3d::mul(y, alt), furos));
    }
    if parafusada {
        let pilha = a.tw + t * lados.len() as f64;
        for yy in &ys {
            let q = soma(centro, &[(x, alma + a.tw / 2. + t), (z, gab), (y, *yy)]);
            p.apertar(q, x, pilha, &tam)?;
            p.furos.push((l.a.membro, l.a.trecho as usize, Furo { p: soma(centro, &[(x, alma - a.tw / 2. - 0.5), (z, gab), (y, *yy)]), eixo: x, d: m.d + 1.5, comp: a.tw + 1. }));
        }
    }
    p.adotado.push(if parafusada {
        format!("{} cantoneira(s) L 76 × 76 × {t} × {alt:.0} mm; {} parafusos {tam}", lados.len(), p.apertos.len())
    } else {
        format!("{} cantoneira(s) L 76 × 76 × {t} × {alt:.0} mm soldada(s); filete {perna:.1} mm", lados.len())
    });
    if c.v != 0. {
        let v = c.v.abs() * 1e3;
        if parafusada {
            let pos: Vec<[f64; 2]> = ys.iter().map(|yy| [gab, *yy]).collect();
            let pf = calc::Parafuso { d: m.d, fub: 800., rosca_no_plano: true, planos: lados.len() as u32 };
            let lf = calc::distancia_livre(m.d + 1.5, borda, (nl > 1).then_some(passo));
            if let Some(g) = calc::grupo(&pos, pf, 0., -v, [0., 0.], calc::contato(m.d, a.tw.min(t * lados.len() as f64), 400., lf)) {
                p.contas.push(g.conta.clone());
                usar(&mut p, g.utilizacao);
            }
            // no apoio cada aba leva a sua parte, em corte simples, com a mesma excentricidade
            let simples = calc::Parafuso { planos: 1, ..pf };
            if let Some(g) = calc::grupo(&pos, simples, 0., -v / lados.len() as f64, [0., 0.], calc::contato(m.d, t.min(t_apoio), 400., lf)) {
                p.contas.push(format!("no apoio, por aba: {}", g.conta));
                usar(&mut p, g.utilizacao);
            }
        } else {
            let (rd, conta) = calc::filete(perna, comprimento_dos_cordoes(&p), 485., 250.);
            p.contas.push(conta);
            usar(&mut p, v / rd);
        }
    }
    Ok(p)
}

/// Dobradiça entre dois montantes paralelos: folhas coplanares na face `n`, canudos alternados e pino.
fn dobradica(l: &Ligacao, c: &Campos, a: &Ponta, b: &Ponta) -> Result<Plano, String> {
    let mut p = Plano::default();
    let z = a.g.z;
    if geo3d::dot(z, b.g.z).abs() < 0.999 {
        return Err("a dobradiça vai entre dois montantes paralelos".into());
    }
    let modelo = DOBRADICAS.iter().find(|d| d.0 == l.modelo.trim()).copied().unwrap_or(DOBRADICAS[1]);
    let (_, mut alt, mut folha, mut t, canudo, pino, mut nf, tam_m) = modelo;
    alt = c.altura.unwrap_or(alt);
    folha = c.largura.map_or(folha, |w| w / 2.);
    t = c.t.unwrap_or(t);
    nf = c.linhas.unwrap_or(nf);
    let tam = tamanho_ou(l, tam_m);
    let m = medidas(&tam)?;
    let entre = geo3d::sub(b.centro_em(b.g.start), a.centro_em(a.g.start));
    let u = geo3d::unit(geo3d::sub(entre, geo3d::mul(z, geo3d::dot(entre, z)))).ok_or("os dois membros estão no mesmo eixo")?;
    let mut n = geo3d::unit(fenkra_kernel::cross(z, u)).ok_or("direção inválida")?;
    if l.inverter {
        n = geo3d::mul(n, -1.);
    }
    let (fa, fb) = (a.alcance(n), geo3d::dot(entre, n) + b.alcance(n));
    let face = fa.max(fb);
    if (fa - fb).abs() > 1. {
        p.avisos.push(format!("as faces dos dois montantes estão desalinhadas em {:.1} mm", (fa - fb).abs()));
    }
    let (ea, eb) = (a.alcance(u), b.alcance(geo3d::mul(u, -1.)));
    let vao = geo3d::dot(entre, u) - ea - eb;
    if vao < -0.5 {
        return Err("os dois montantes se sobrepõem: afaste a folha da porta".into());
    }
    let sobre = folha - vao / 2.;
    if sobre < m.arruela_d {
        return Err(format!("o vão de {vao:.1} mm deixa a folha com só {sobre:.1} mm sobre o montante: aumente a largura da dobradiça"));
    }
    if sobre > 2. * (a.alcance(u) + a.alcance(geo3d::mul(u, -1.))).min(b.alcance(u) + b.alcance(geo3d::mul(u, -1.))) / 2. + 1e-6 {
        p.avisos.push("a folha da dobradiça passa da largura do montante".into());
    }
    let pos = c.posicao.unwrap_or(150. + alt / 2.);
    let comp = geo3d::dist(a.g.start, a.g.end);
    if pos - alt / 2. < -1e-6 || pos + alt / 2. > comp + 1e-6 {
        return Err(format!("a dobradiça sai do montante de {comp:.0} mm: ajuste a posição"));
    }
    // origem: centro da seção de A na altura pedida, sobre a face, na linha do pino
    let o = soma(a.centro_em(soma(a.g.start, &[(z, pos)])), &[(u, ea + vao / 2.), (n, face)]);
    let eixo = soma(o, &[(n, canudo / 2.)]);
    let q = |du: f64, dn: f64, dz: f64| soma(o, &[(u, du), (n, dn), (z, dz)]);
    let seg = alt / 5.;
    let parafusada = l.fixacao == Fixacao::Parafusado;
    let perna = c.perna.unwrap_or(t);
    for (lado, quem, nome) in [(-1., l.a, "Folha fixa da dobradiça"), (1., l.b.ok_or("escolha o segundo montante")?, "Folha móvel da dobradiça")] {
        let inicio = canudo / 2. + 0.3;
        let placa = vec![q(lado * folha, 0., -alt / 2.), q(lado * inicio, 0., -alt / 2.), q(lado * inicio, 0., alt / 2.), q(lado * folha, 0., alt / 2.)];
        let mut formas = vec![Forma::Prisma { pts: placa, v: geo3d::mul(n, t) }];
        let primeiro = if lado < 0. { 0 } else { 1 };
        for i in (primeiro..5).step_by(2) {
            let (z0, z1) = (-alt / 2. + seg * i as f64 + 0.15, -alt / 2. + seg * (i + 1) as f64 - 0.15);
            let lingua = vec![q(lado * inicio, 0., z0), q(lado * pino / 2., 0., z0), q(lado * pino / 2., 0., z1), q(lado * inicio, 0., z1)];
            formas.push(Forma::Prisma { pts: lingua, v: geo3d::mul(n, t) });
            formas.push(Forma::Tubo { base: soma(eixo, &[(z, z0)]), eixo: z, d: canudo, d_int: pino, comp: z1 - z0 });
        }
        let mut furos = vec![Furo { p: soma(eixo, &[(z, -alt / 2. - 1.)]), eixo: z, d: pino, comp: alt + 2. }];
        if parafusada {
            let du = lado * (vao / 2. + sobre / 2.);
            let membro = if lado < 0. { a } else { b };
            let cm = membro.centro_em(soma(membro.g.start, &[(membro.g.z, geo3d::dot(geo3d::sub(o, membro.g.start), membro.g.z))]));
            let beira = alt / 2. - (1.75 * m.d).max(alt / 10.);
            let beira = c.borda.map_or(beira, |b| alt / 2. - b);
            let zs: Vec<f64> = if nf == 1 { vec![0.] } else { (0..nf).map(|i| -beira + 2. * beira * i as f64 / (nf - 1) as f64).collect() };
            conferir_distancias(&mut p, m.d, (sobre / 2.).min(alt / 2. - beira), (nf > 1).then(|| 2. * beira / (nf - 1) as f64));
            for dz in zs {
                let na_face = q(du, 0., dz);
                // o trecho que o parafuso atravessa no montante
                let rel = geo3d::sub(na_face, geo3d::add(cm, geo3d::mul(membro.g.z, geo3d::dot(geo3d::sub(na_face, cm), membro.g.z))));
                let lateral = geo3d::sub(rel, geo3d::mul(n, geo3d::dot(rel, n)));
                let de = geo3d::add(lateral, geo3d::mul(n, membro.alcance(n) + 1.));
                let dir = geo3d::mul(n, -1.);
                let mat = membro.material([geo3d::dot(de, membro.g.x), geo3d::dot(de, membro.g.y)], [geo3d::dot(dir, membro.g.x), geo3d::dot(dir, membro.g.y)]);
                let primeiro = *mat.first().ok_or("o furo da dobradiça cai fora do montante")?;
                let mut atravessa = if membro.tubular() { mat[mat.len() - 1].1 } else { primeiro.1 } - 1.;
                // tubo largo demais para parafuso passante: aperta só a parede da frente
                if membro.tubular() && comprimento_do_parafuso(&tam, t + atravessa).is_err() {
                    atravessa = primeiro.1 - 1.;
                    p.avisos.push("tubo largo demais para parafuso passante: fixação só na parede da frente (use porca-rebite)".into());
                }
                furos.push(Furo { p: q(du, -1., dz), eixo: n, d: m.d + 0.5, comp: t + 2. });
                p.furos.push((quem.membro, quem.trecho as usize, Furo { p: q(du, 0.5, dz), eixo: dir, d: m.d + 0.5, comp: atravessa + 1. }));
                p.apertar(q(du, t, dz), n, t + atravessa, &tam)?;
            }
        } else {
            let e = q(lado * folha, 0., 0.);
            p.cordoes.push(reta(soma(e, &[(z, -alt / 2.)]), soma(e, &[(z, alt / 2.)]), geo3d::mul(u, lado), n, perna.min(t)));
        }
        p.pecas.push(Peca { nome: nome.into(), formas, furos, fixador: false });
    }
    p.pecas.push(Peca { nome: "Pino da dobradiça".into(), formas: vec![Forma::Tubo { base: soma(eixo, &[(z, -alt / 2. - 2.)]), eixo: z, d: pino - 0.2, d_int: 0., comp: alt + 4. }], furos: vec![], fixador: true });
    p.adotado.push(if parafusada {
        format!("{}: altura {alt:.0}, folha {folha:.0} × {t} mm, pino {pino:.0}; {} parafusos {tam}", modelo.0, p.apertos.len())
    } else {
        format!("{}: altura {alt:.0}, folha {folha:.0} × {t} mm, pino {pino:.0}; soldada, filete {:.1} mm", modelo.0, perna.min(t))
    });
    Ok(p)
}

/// O plano da ligação a partir das pontas (geometria sem o recuo das próprias ligações).
pub(super) fn planejar(l: &Ligacao, vars: &Vars, a: &Ponta, b: Option<&Ponta>) -> Result<Plano, String> {
    let c = campos(l, vars)?;
    let dois = || b.ok_or_else(|| format!("{}: escolha o segundo membro", l.tipo.rotulo()));
    let mut p = match l.tipo {
        TipoLigacao::PlacaDeBase => base(l, &c, a)?,
        TipoLigacao::Emenda => emenda(l, &c, a, dois()?)?,
        TipoLigacao::PlacaDeTopo => topo(l, &c, a, dois()?)?,
        TipoLigacao::Cantoneira => cantoneira(l, &c, a, dois()?)?,
        TipoLigacao::Dobradica => dobradica(l, &c, a, dois()?)?,
    };
    if !p.contas.is_empty() {
        p.contas.push(PREDIM.into());
    }
    p.avisos.dedup();
    Ok(p)
}
