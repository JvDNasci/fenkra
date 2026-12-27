// SPDX-License-Identifier: LGPL-2.1-or-later
//! Conferência do movimento contra a montagem (B676, ADR 0169): o que o corpo encosta, quanto sobra em volta
//! dele, se a mão chega, se o peso está em cima do apoio e a nota da postura, ação por ação.
//!
//! O corpo entra como cápsulas (um eixo com raio) e as peças como malha. A distância é medida em pontos do
//! eixo a cada 25 mm, em 10 instantes por segundo: uma ponta fina entre dois pontos pode passar, e a folga
//! informada tem uns poucos milímetros de incerteza. É conferência de projeto, não ensaio.

use super::animacao::{avaliar, Amostra};
use super::corpo::{largura, Esqueleto, Seg, DIR, ESQ, TRONCO};
use super::medidas::Medidas;
use super::pecas::Pecas;
use super::roteiro::{Instante, Movimento, TAXA};
use super::Manequim;
use crate::interferencia::formas_por_no;
use crate::load::PartCache;
use crate::view::shown;
use crate::{cross, dot, norm, sub, Assembly, NodeKind, Placement, V3};
use fenkra_core::Id;
use fenkra_solidos::fenkra_malha::{Bvh, Malha};
use std::collections::HashMap;
use std::path::Path;

/// Menos que isto dentro da peça é a grossura da roupa, não choque (mm).
pub const TOL_CHOQUE: f64 = 5.;
/// Falta de alcance que ainda conta como mão no lugar (mm).
pub const TOL_ALCANCE: f64 = super::CHEGOU;
/// Folga que o relatório já mostra como aperto (mm). Critério do Fenkra.
pub const APERTO: f64 = 50.;
/// A partir destas notas, RULA e REBA pedem mudança logo (nível 2 dos dois métodos).
pub const RULA_RUIM: u8 = 5;
pub const REBA_RUIM: u8 = 8;
const PASSO_DO_EIXO: f64 = 25.;
/// Além disto a peça não interessa para a folga (mm).
const LONGE: f64 = 400.;
/// Um a cada tantos instantes do movimento entra na conferência.
const SALTO: usize = (TAXA / 10.) as usize;

struct Peca {
    comp: Id,
    nome: String,
    arvore: Bvh,
    caixa: (V3, V3),
    /// arestas para o desenho, no sistema da peça
    fios: Vec<[V3; 2]>,
    /// linhas ao longo das superfícies curvas, com a normal de cada lado: um tubo não tem quina e só aparece pelo
    /// contorno, que depende de onde se olha
    curvas: Vec<[V3; 4]>,
}

/// Linhas compridas da malha em que a superfície vira um pouco: as geratrizes de tubos e cantos arredondados.
fn curvas_da_malha(m: &Malha) -> Vec<[V3; 4]> {
    /// mais curta que isto a linha é de furo ou parafuso e só pesa na página (mm)
    const CURTA: f64 = 80.;
    let p = |i: u32| m.pos[i as usize];
    let mut lados: HashMap<(u32, u32), Vec<V3>> = HashMap::new();
    for t in &m.tris {
        let n = cross(sub(p(t[1]), p(t[0])), sub(p(t[2]), p(t[0])));
        let area = norm(n);
        if area < 1e-9 {
            continue;
        }
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            lados.entry((a.min(b), a.max(b))).or_default().push(n.map(|x| x / area));
        }
    }
    let mut v: Vec<_> = lados
        .into_iter()
        .filter(|((a, b), n)| n.len() == 2 && dot(n[0], n[1]) < 0.9999 && dot(n[0], n[1]) > 0.8 && norm(sub(p(*b), p(*a))) > CURTA)
        .collect();
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|((a, b), n)| [p(a), p(b), n[0], n[1]]).collect()
}

/// As peças da montagem prontas para medir: cada uma no próprio sistema, para andar sem refazer a árvore.
pub struct Cena {
    pecas: Vec<Peca>,
    lugares: HashMap<Id, Placement>,
    /// componentes que ficaram fora da conta: arquivo que não abriu, peça sem corpo ou só para visualização
    pub sem_conferir: Vec<String>,
}

impl Cena {
    pub fn da_montagem(a: &Assembly, dir: Option<&Path>, cache: &mut PartCache) -> Result<Cena, String> {
        let mut pecas = vec![];
        for (lado, formas) in formas_por_no(a, dir, cache) {
            let volta = a.lugar(lado.comp).unwrap_or_default().inverse();
            let ponto = |p: &[f32]| volta.point([f64::from(p[0]), f64::from(p[1]), f64::from(p[2])]);
            let mut m = Malha::default();
            let mut fios = vec![];
            for s in &formas {
                let k = s.mesh_angle(1., 0.35).map_err(|e| format!("{}: {}", lado.nome, e.0))?;
                let base = m.pos.len() as u32;
                m.pos.extend(k.positions.chunks_exact(3).map(ponto));
                m.tris.extend(k.indices.chunks_exact(3).map(|t| [t[0] + base, t[1] + base, t[2] + base]));
                fios.extend(k.edges.chunks_exact(6).map(|s| [ponto(&s[..3]), ponto(&s[3..])]));
            }
            let Some(caixa) = m.caixa() else { continue };
            pecas.push(Peca { comp: lado.comp, nome: lado.nome, arvore: Bvh::nova(&m), caixa, fios, curvas: curvas_da_malha(&m) });
        }
        let lugares = pecas.iter().filter_map(|p| Some((p.comp, a.lugar(p.comp)?))).collect();
        let entrou = |id: Id| pecas.iter().any(|p: &Peca| p.comp == id);
        let sem_conferir = a.nodes.iter().filter(|n| !matches!(n.kind, NodeKind::Group) && !entrou(n.id) && shown(a, n.id)).map(|n| n.name.clone()).collect();
        Ok(Cena { pecas, lugares, sem_conferir })
    }

    fn lugar(&self, comp: Id, quadro: Option<&HashMap<Id, Placement>>) -> Placement {
        quadro.and_then(|q| q.get(&comp)).or_else(|| self.lugares.get(&comp)).copied().unwrap_or_default()
    }

    /// Arestas de cada peça para o desenho do relatório, das mais compridas para as menores, até `max` no
    /// total. Devolve a peça e as linhas no sistema dela.
    pub(super) fn fios(&self, max: usize) -> Vec<(Id, Vec<[V3; 2]>)> {
        let mut todos: Vec<(f64, usize, [V3; 2])> = self.pecas.iter().enumerate().flat_map(|(i, p)| p.fios.iter().map(move |f| (norm(sub(f[1], f[0])), i, *f))).filter(|x| x.0 > 1.).collect();
        todos.sort_by(|a, b| b.0.total_cmp(&a.0));
        todos.truncate(max);
        let mut v: Vec<(Id, Vec<[V3; 2]>)> = self.pecas.iter().map(|p| (p.comp, vec![])).collect();
        for (_, i, f) in todos {
            v[i].1.push(f);
        }
        v
    }

    /// Linhas de contorno das superfícies curvas de uma peça, no sistema dela.
    pub(super) fn curvas(&self, comp: Id) -> Vec<[V3; 4]> {
        const MAXIMO: usize = 3000;
        self.pecas.iter().filter(|p| p.comp == comp).flat_map(|p| p.curvas.iter().copied()).take(MAXIMO).collect()
    }

    pub(super) fn lugar_no_tempo(&self, comp: Id, pecas: &Pecas, t: f64) -> Placement {
        self.lugar(comp, pecas.em(t))
    }
}

// ------------------------------------------------------------------ corpo em cápsulas

struct Capsula {
    seg: Seg,
    a: V3,
    b: V3,
    raio: f64,
}

/// Corpo simples para medir distância: dentro da figura desenhada, para o choque apontado ser choque.
fn capsulas(m: &Medidas, e: &Esqueleto) -> Vec<Capsula> {
    let k = largura(m);
    let ombro = m.altura_ombro - m.altura_quadril;
    let topo = m.estatura - m.altura_pescoco;
    let c = |seg: Seg, l: &Placement, a: V3, b: V3, raio: f64| Capsula { seg, a: l.point(a), b: l.point(b), raio };
    let cabeca = 0.5 * m.largura_cabeca;
    let mut v = vec![c(Seg::Cabeca, &e.cabeca, [6., 0., topo - cabeca], [6., 0., 0.28 * topo], cabeca)];
    for s in [1., -1.] {
        let (rq, rt) = (0.45 * m.fundo_quadril, 0.45 * m.fundo_torax);
        v.push(c(Seg::Tronco, &e.tronco, [0., s * (0.48 * m.largura_quadril - rq), 0.], [0., s * (0.48 * m.largura_cintura - rq).max(0.), 0.4 * ombro], rq));
        v.push(c(Seg::Tronco, &e.tronco, [0., s * (0.48 * m.largura_torax - rt).max(0.), 0.45 * ombro], [0., s * (0.48 * m.largura_torax - rt).max(0.), 0.85 * ombro], rt));
    }
    let coxa = m.altura_quadril - m.altura_joelho;
    let perna = m.altura_joelho - m.altura_tornozelo;
    let segs = [[Seg::BracoE, Seg::AntebracoE, Seg::MaoE, Seg::CoxaE, Seg::PernaE, Seg::PeE], [Seg::BracoD, Seg::AntebracoD, Seg::MaoD, Seg::CoxaD, Seg::PernaD, Seg::PeD]];
    for l in [ESQ, DIR] {
        let s = segs[l];
        v.push(c(s[0], &e.braco[l], [0.; 3], [0., 0., -m.braco], 40. * k));
        v.push(c(s[1], &e.antebraco[l], [0.; 3], [0., 0., 40. - m.antebraco], 32. * k));
        v.push(c(s[2], &e.mao[l], [0., 0., -20.], [0., 0., 15. - m.mao], 14.));
        v.push(c(s[3], &e.coxa[l], [0., 0., -0.15 * coxa], [0., 0., -0.9 * coxa], 66. * k));
        v.push(c(s[4], &e.perna[l], [0., 0., -8.], [0., 0., -0.92 * perna], 42. * k));
        // o pé inteiro no chão fica 10 mm acima dele; na ponta, quem encosta é a sola, e isso não é choque
        if e.pe[l].rot[0][2] > -0.35 {
            let z = 40. - m.altura_tornozelo;
            v.push(c(s[5], &e.pe[l], [35. - 0.25 * m.pe, 0., z], [0.75 * m.pe - 35., 0., z], 30.));
        }
    }
    v
}

/// Distância da superfície da cápsula até a peça e o ponto da peça mais perto, no sistema dela.
fn distancia(c: &Capsula, p: &Peca, l: &Placement) -> Option<(f64, V3)> {
    let (a, b) = (l.to_local(c.a), l.to_local(c.b));
    let fora = |i: usize| (p.caixa.0[i] - a[i].max(b[i])).max(a[i].min(b[i]) - p.caixa.1[i]);
    if (0..3).any(|i| fora(i) > c.raio + LONGE) {
        return None;
    }
    let n = (norm(sub(b, a)) / PASSO_DO_EIXO).ceil().max(1.) as usize;
    (0..=n)
        .filter_map(|i| {
            let k = i as f64 / n as f64;
            p.arvore.mais_proximo([0, 1, 2].map(|j| a[j] + (b[j] - a[j]) * k))
        })
        .min_by(|x, y| x.distancia.total_cmp(&y.distancia))
        .map(|x| (x.distancia - c.raio, x.ponto))
}

// ------------------------------------------------------------------ resultado

/// O corpo entrou numa peça durante a ação.
#[derive(Clone, Debug)]
pub struct Choque {
    pub peca: String,
    pub parte: Seg,
    /// quanto entrou, no pior instante (mm)
    pub quanto: f64,
    pub t: f64,
    /// segundos encostando
    pub dura: f64,
    /// ponto da peça, no mundo
    pub onde: V3,
}

/// O lugar mais apertado de uma ação, fora choque.
#[derive(Clone, Debug)]
pub struct Folga {
    pub peca: String,
    pub parte: Seg,
    pub mm: f64,
    pub t: f64,
}

#[derive(Clone, Debug)]
pub struct Resumo {
    pub nome: String,
    pub inicio: f64,
    pub fim: f64,
    /// pior nota e quando
    pub rula: (u8, f64),
    pub reba: (u8, f64),
    /// segundos com RULA ou REBA pedindo mudança logo
    pub tempo_ruim: f64,
    pub conforto: f64,
    /// instante da pior postura, o que vai para a figura
    pub pior: f64,
    pub tronco: f64,
    pub choques: Vec<Choque>,
    pub folga: Option<Folga>,
    /// quanto faltou para a mão chegar, qual mão e quando
    pub falta: Option<(f64, usize, f64)>,
    /// menor folga do peso até a borda do apoio, com os dois pés no chão e fora da caminhada: valor, quando e se havia mão segurando
    pub equilibrio: Option<(f64, f64, bool)>,
    /// altura livre acima da cabeça
    pub altura_livre: Option<(f64, f64)>,
    /// parte do pé que passa para fora do piso (mm)
    pub pe_para_fora: f64,
}

#[derive(Clone, Debug)]
pub struct Avaliacao {
    pub etapas: Vec<Resumo>,
    pub serie: Vec<Amostra>,
    pub duracao: f64,
}

impl Avaliacao {
    pub fn tempo_ruim(&self) -> f64 {
        self.etapas.iter().map(|e| e.tempo_ruim).sum()
    }

    pub fn pior_rula(&self) -> u8 {
        self.etapas.iter().map(|e| e.rula.0).max().unwrap_or(0)
    }

    pub fn pior_reba(&self) -> u8 {
        self.etapas.iter().map(|e| e.reba.0).max().unwrap_or(0)
    }

    pub fn choques(&self) -> usize {
        self.etapas.iter().map(|e| e.choques.len()).sum()
    }
}

fn ruim(a: &Amostra) -> bool {
    a.rula >= RULA_RUIM || a.reba >= REBA_RUIM
}

/// Passa o movimento inteiro contra a cena.
pub fn conferir(m: &Manequim, mov: &Movimento, cena: &Cena, pecas: &Pecas) -> Avaliacao {
    let mut etapas: Vec<Resumo> = mov
        .marcas
        .iter()
        .enumerate()
        .map(|(i, x)| Resumo {
            nome: x.nome.clone(),
            inicio: x.t,
            fim: mov.marcas.get(i + 1).map_or(mov.duracao(), |y| y.t),
            rula: (0, x.t),
            reba: (0, x.t),
            tempo_ruim: 0.,
            conforto: 100.,
            pior: x.t,
            tronco: 0.,
            choques: vec![],
            folga: None,
            falta: None,
            equilibrio: None,
            altura_livre: None,
            pe_para_fora: 0.,
        })
        .collect();
    let mut serie = vec![];
    let dt = SALTO as f64 / TAXA;
    let mut piores = vec![(-1i32, 0.); etapas.len()];
    for i in mov.instantes.iter().step_by(SALTO) {
        let Some(r) = etapas.get_mut(i.etapa) else { continue };
        let a = avaliar(m, &i.postura, i.t);
        if a.rula > r.rula.0 {
            r.rula = (a.rula, i.t);
        }
        if a.reba > r.reba.0 {
            r.reba = (a.reba, i.t);
        }
        // a figura mostra a postura de pior nota; no empate, a de menor conforto
        let nota = a.rula as i32 * 15 + a.reba as i32 * 7;
        let p = &mut piores[i.etapa];
        if nota > p.0 || (nota == p.0 && a.indice < p.1) {
            *p = (nota, a.indice);
            r.pior = i.t;
        }
        r.conforto = r.conforto.min(a.indice);
        r.tronco = r.tronco.max(i.postura.g[TRONCO]);
        if ruim(&a) {
            r.tempo_ruim += dt;
        }
        serie.push(a);
        do_corpo(m, i, r);
        contra_as_pecas(m, i, cena, pecas, dt, r);
    }
    for r in &mut etapas {
        r.choques.sort_by(|a, b| b.quanto.total_cmp(&a.quanto));
    }
    Avaliacao { etapas, serie, duracao: mov.duracao() }
}

fn do_corpo(m: &Manequim, i: &Instante, r: &mut Resumo) {
    for l in [ESQ, DIR] {
        if i.erro_mao[l] > TOL_ALCANCE && r.falta.is_none_or(|f| i.erro_mao[l] > f.0) {
            r.falta = Some((i.erro_mao[l], l, i.t));
        }
        if i.pes[l].plantado {
            r.pe_para_fora = r.pe_para_fora.max(m.medidas.pe - i.pes[l].pegada.apoiado);
        }
    }
    // com um pé no ar o corpo vai de um apoio ao outro e passa por fora dos dois: isso é dar um passo, não cair
    if let Some(f) = i.equilibrio.filter(|_| !i.andando && i.pes.iter().all(|p| p.plantado)) {
        if r.equilibrio.is_none_or(|x| f < x.0) {
            r.equilibrio = Some((f, i.t, i.maos.iter().any(Option::is_some)));
        }
    }
}

fn contra_as_pecas(m: &Manequim, i: &Instante, cena: &Cena, pecas: &Pecas, dt: f64, r: &mut Resumo) {
    let e = super::corpo::esqueleto(&m.medidas, &i.postura).no_mundo(&i.lugar.placement());
    let quadro = pecas.em(i.t);
    let corpo = capsulas(&m.medidas, &e);
    let topo = e.cabeca.point([0., 0., m.medidas.estatura - m.medidas.altura_pescoco]);
    let base = e.cabeca.point([0., 0., 0.4 * (m.medidas.estatura - m.medidas.altura_pescoco)]);
    // uma parte do corpo conta um choque por peça em cada instante, o mais fundo
    let mut agora: Vec<Choque> = vec![];
    for p in &cena.pecas {
        let l = cena.lugar(p.comp, quadro);
        for c in &corpo {
            // a mão que segura encosta de propósito
            let segura = (c.seg == Seg::MaoE && i.mao_ocupada[ESQ]) || (c.seg == Seg::MaoD && i.mao_ocupada[DIR]);
            if segura {
                continue;
            }
            let Some((d, onde)) = distancia(c, p, &l) else { continue };
            if d < -TOL_CHOQUE {
                let novo = Choque { peca: p.nome.clone(), parte: c.seg, quanto: -d, t: i.t, dura: dt, onde: l.point(onde) };
                match agora.iter_mut().find(|x| x.parte == novo.parte && x.peca == novo.peca) {
                    Some(x) if x.quanto < novo.quanto => *x = novo,
                    Some(_) => {}
                    None => agora.push(novo),
                }
            } else if !matches!(c.seg, Seg::PeE | Seg::PeD) && r.folga.as_ref().is_none_or(|f| d < f.mm) {
                // o pé vive perto do piso: a folga dele não diz nada
                r.folga = Some(Folga { peca: p.nome.clone(), parte: c.seg, mm: d.max(0.), t: i.t });
            }
        }
        for (dx, dy) in [(0., 0.), (70., 0.), (-70., 0.), (0., 55.), (0., -55.)] {
            let o = l.to_local([base[0] + dx, base[1] + dy, base[2]]);
            if let Some((h, _)) = p.arvore.raio(o, l.dir_to_local([0., 0., 1.])) {
                let livre = h - (topo[2] - base[2]);
                if r.altura_livre.is_none_or(|x| livre < x.0) {
                    r.altura_livre = Some((livre, i.t));
                }
            }
        }
    }
    for c in agora {
        match r.choques.iter_mut().find(|x| x.parte == c.parte && x.peca == c.peca) {
            Some(x) => {
                let dura = x.dura + dt;
                if c.quanto > x.quanto {
                    *x = c;
                }
                x.dura = dura;
            }
            None => r.choques.push(c),
        }
    }
}

/// Junta os choques da mesma peça numa ação: quem lê quer saber que bate no guarda-corpo, não oito partes.
pub(super) fn por_peca(r: &Resumo) -> Vec<(&Choque, Vec<Seg>)> {
    let mut v: Vec<(&Choque, Vec<Seg>)> = vec![];
    for c in &r.choques {
        match v.iter_mut().find(|(x, _)| x.peca == c.peca) {
            Some((_, partes)) => partes.push(c.parte),
            None => v.push((c, vec![c.parte])),
        }
    }
    v
}

#[cfg(test)]
mod testes {
    use super::super::corpo::{self, Postura};
    use super::super::medidas::{Percentil, Sexo};
    use super::super::roteiro::{simular, Acao, Etapa};
    use super::super::Lugar;
    use super::*;

    fn caixa(comp: Id, nome: &str, a: V3, b: V3) -> Peca {
        let pos: Vec<V3> = (0..8).map(|i| [if i & 1 > 0 { b[0] } else { a[0] }, if i & 2 > 0 { b[1] } else { a[1] }, if i & 4 > 0 { b[2] } else { a[2] }]).collect();
        let quads: [[u32; 4]; 6] = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        let tris = quads.iter().flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]]).collect();
        let m = Malha { pos, tris, ..Default::default() };
        Peca { comp, nome: nome.into(), arvore: Bvh::nova(&m), caixa: (a, b), fios: vec![[a, b]], curvas: vec![] }
    }

    /// Um tubo de 24 lados e 1000 mm: 24 linhas ao longo dele, nenhuma nas diagonais planas, e duas viram contorno
    /// de qualquer lado que se olhe.
    #[test]
    fn tubo_redondo_aparece_no_desenho() {
        let anel = |x: f64| (0..24).map(move |i| f64::from(i) * std::f64::consts::TAU / 24.).map(move |a| [x, 21. * a.cos(), 21. * a.sin()]);
        let pos: Vec<V3> = anel(0.).chain(anel(1000.)).collect();
        let tris = (0..24u32).flat_map(|i| { let j = (i + 1) % 24; [[i, j, j + 24], [i, j + 24, i + 24]] }).collect();
        let v = curvas_da_malha(&Malha { pos, tris, ..Default::default() });
        assert_eq!(v.len(), 24);
        for olho in [[0., 0.3, 1.], [0.5, -1., 0.2]] {
            assert_eq!(v.iter().filter(|l| (dot(l[2], olho) > 0.) != (dot(l[3], olho) > 0.)).count(), 2);
        }
    }

    /// Nenhuma cápsula sai da figura do corpo de pé: a mais baixa fica acima do piso, a mais alta no topo.
    #[test]
    fn capsulas_cabem_no_corpo() {
        let m = Medidas::default();
        let v = capsulas(&m, &corpo::esqueleto(&m, &Postura::default()));
        let baixo = v.iter().map(|c| c.a[2].min(c.b[2]) - c.raio).fold(f64::INFINITY, f64::min);
        let alto = v.iter().map(|c| c.a[2].max(c.b[2]) + c.raio).fold(0., f64::max);
        assert!((baixo - 10.).abs() < 1e-6 && (alto - 1755.).abs() < 1e-6, "{baixo} a {alto}");
    }

    /// Parado embaixo de uma viga a 1800 mm: sobram 45 mm acima dos 1755. Com a viga a 1700, a cabeça bate.
    /// Uma parede a 400 mm do meio do corpo não encosta e a folga sai dela.
    #[test]
    fn viga_baixa_bate_na_cabeca() {
        let m = Manequim::novo(Id(1), "Operador".into(), Sexo::Masculino, Percentil::P50);
        let mov = simular(&m.medidas, &Lugar::default(), &[Etapa { nome: "Esperar".into(), acao: Acao::Esperar { tempo: 1. } }]).unwrap();
        let mede = |z: f64| {
            let cena = Cena { pecas: vec![caixa(Id(5), "Viga", [-200., -500., z], [200., 500., z + 100.]), caixa(Id(6), "Parede", [400., -500., 0.], [450., 500., 1500.])], lugares: HashMap::new(), sem_conferir: vec![] };
            conferir(&m, &mov, &cena, &Pecas::default())
        };
        let a = mede(1800.);
        assert_eq!((a.etapas.len(), a.choques()), (1, 0), "{:?}", a.etapas[0].choques);
        let (livre, _) = a.etapas[0].altura_livre.unwrap();
        assert!((livre - 45.).abs() < 8., "livre {livre}");
        assert!(a.etapas[0].folga.is_some() && a.etapas[0].equilibrio.unwrap().0 > 20.);
        let b = mede(1700.);
        let c = &b.etapas[0].choques[0];
        assert!(c.parte == Seg::Cabeca && c.peca == "Viga" && c.quanto > 30. && c.dura > 0.5, "{c:?}");
        assert!(b.etapas[0].altura_livre.unwrap().0 < 0.);
    }
}
