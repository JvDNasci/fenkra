// SPDX-License-Identifier: LGPL-2.1-or-later
//! Envelope de movimento e folga ao longo do curso (B122). Quem desenha é `fenkra-app/asm_varrido.rs`.
//!
//! 1. [`amostrar`] leva uma junta de um valor a outro numa cópia da montagem, pelo solucionador de
//!    sempre, e guarda a posição de cada componente. Se o mecanismo trava ou bate no limite, a lista
//!    para ali e diz onde;
//! 2. [`folga`] mede, em cada posição, a menor distância entre as malhas das peças que mudaram de lugar
//!    uma em relação à outra. Se elas se atravessam, mede o volume comum;
//! 3. [`envelope`] une as posições das peças que se movem numa malha só, guardada na montagem com a
//!    receita. A assinatura diz quando a receita, as juntas ou as peças mudaram depois.
//!
//! As contas são por amostragem e sobre malhas: a precisão da malha e a distância entre posições saem
//! junto do resultado.

use crate::interferencia::{formas_por_no, Lado, TOL_PADRAO};
use crate::kin::{self, Grau};
use crate::load::{full_path, PartCache};
use crate::*;
use fenkra_solidos::corpo_malha::malha_da_forma;
use fenkra_solidos::fenkra_malha::booleana::{booleana, OpMalha};
use fenkra_solidos::fenkra_malha::{embutir, juntar, varrido, Bvh, Malha};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Posições por curso: menos que isto não mede a flecha do arco; mais que isto trava a tela.
pub const POSICOES: std::ops::RangeInclusive<usize> = 3..=181;
/// Diferença aceita entre o valor pedido e o que o mecanismo alcançou (graus ou mm).
const TOL_VALOR: f64 = 0.02;
/// Giro ou avanço entre a posição atual e a primeira do curso vai em pedaços deste tamanho.
const PEDACO: f64 = 45.;

/// O que mover, de onde até onde e com que finura.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Receita {
    pub junta: Id,
    pub grau: Grau,
    pub de: f64,
    pub ate: f64,
    pub posicoes: usize,
    /// desvio máximo da malha das peças (mm)
    pub precisao: f64,
    /// peças do envelope; vazio = todas as que se movem
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pecas: Vec<Id>,
}

impl Receita {
    /// Receita de partida de um grau: a faixa dos limites da junta, ou a de fábrica.
    pub fn nova(j: &kin::Joint, grau: Grau) -> Receita {
        let (de, ate) = j.limites.faixa(grau).ou(grau.padrao());
        Receita { junta: j.id, grau, de, ate, posicoes: 37, precisao: 0.1, pecas: vec![] }
    }

    fn conferir(&self) -> Result<(), String> {
        if !(self.de.is_finite() && self.ate.is_finite()) || (self.ate - self.de).abs() < 1e-6 {
            return Err("o curso é zero: digite valores diferentes em De e Até".into());
        }
        if !POSICOES.contains(&self.posicoes) {
            return Err("o número de posições vai de 3 a 181".into());
        }
        if !(self.precisao > 0. && self.precisao.is_finite()) {
            return Err("a precisão da malha precisa ser maior que zero".into());
        }
        Ok(())
    }
}

/// Uma posição do curso.
#[derive(Clone, Debug)]
pub struct Quadro {
    pub valor: f64,
    pub lugares: HashMap<Id, Placement>,
}

#[derive(Clone, Debug)]
pub struct Movimento {
    pub quadros: Vec<Quadro>,
    /// componentes que mudam de lugar no curso
    pub moveis: Vec<Id>,
    /// valor em que o mecanismo parou antes do fim (batente ou travamento)
    pub parou: Option<f64>,
}

fn igual(a: &Placement, b: &Placement) -> bool {
    norm(sub(a.origin, b.origin)) < 1e-6 && (0..3).all(|k| norm(sub(a.rot[k], b.rot[k])) < 1e-9)
}

fn volta(d: f64) -> f64 {
    d - 360. * (d / 360.).round()
}

/// Leva a cópia ao valor e devolve o valor alcançado, perto do pedido.
fn levar(c: &mut Assembly, r: &Receita, v: f64) -> Option<f64> {
    let rep = kin::levar_a(c, r.junta, r.grau, v);
    let j = c.joints.iter().find(|j| j.id == r.junta)?;
    let d = kin::medir_grau(j, r.grau, &c.lugar(j.a.comp)?, &c.lugar(j.b.comp)?) - v;
    let d = if r.grau == Grau::Giro { volta(d) } else { d };
    (rep.converged && d.abs() <= TOL_VALOR).then_some(v + d)
}

/// Percorre o curso numa cópia: a montagem recebida não muda.
pub fn amostrar(a: &Assembly, r: &Receita) -> Result<Movimento, String> {
    r.conferir()?;
    let j = a.joints.iter().find(|j| j.id == r.junta && !j.suppressed).ok_or("a junta deste curso não existe mais ou está suprimida")?;
    if !j.kind.graus().contains(&r.grau) {
        return Err("a junta não tem este movimento".into());
    }
    if !kin::aceita_levar(j, r.grau) {
        return Err("a junta tem um comando gravado neste movimento: desligue-o em Simular, na seção Tempo".into());
    }
    let mut c = a.clone();
    let (pa, pb) = c.lugar(j.a.comp).zip(c.lugar(j.b.comp)).ok_or("a junta aponta para uma peça que não existe mais")?;
    let agora = kin::medir_grau(j, r.grau, &pa, &pb);
    // ida ao começo em pedaços: meia volta de uma vez não diz ao solucionador para que lado girar
    let falta = r.de - agora;
    let n = (falta.abs() / PEDACO).ceil().max(1.) as usize;
    for k in 1..n {
        levar(&mut c, r, agora + falta * k as f64 / n as f64);
    }
    let mut quadros: Vec<Quadro> = vec![];
    let mut parou = None;
    for i in 0..r.posicoes {
        let v = r.de + (r.ate - r.de) * i as f64 / (r.posicoes - 1) as f64;
        match levar(&mut c, r, v) {
            Some(valor) => quadros.push(Quadro { valor, lugares: c.nodes.iter().map(|n| (n.id, n.placement)).collect() }),
            None => {
                parou = Some(quadros.last().map_or(r.de, |q| q.valor));
                break;
            }
        }
    }
    if quadros.len() < *POSICOES.start() {
        return Err("o mecanismo não chega a este curso: confira os limites da junta, o que está fixo e os valores De e Até".into());
    }
    let primeiro = &quadros[0].lugares;
    let moveis: Vec<Id> = a.nodes.iter().map(|n| n.id).filter(|id| quadros.iter().any(|q| !igual(&q.lugares[id], &primeiro[id]))).collect();
    if moveis.is_empty() {
        return Err("nenhuma peça se move neste curso: as duas peças da junta estão fixas?".into());
    }
    Ok(Movimento { quadros, moveis, parou })
}

/// Uma peça ou subconjunto com a malha na posição atual da montagem.
pub(crate) struct Corpo {
    pub(crate) lado: Lado,
    pub(crate) malha: Malha,
    /// inverso da posição atual: tira a malha do mundo antes de pôr em outra posição
    volta: Placement,
    /// um ponto de cada casca, para saber se ela está dentro de outra peça
    pub(crate) sementes: Vec<V3>,
}

pub(crate) fn corpos(a: &Assembly, dir: Option<&Path>, cache: &mut PartCache, precisao: f64) -> Result<Vec<Corpo>, String> {
    let mut v = vec![];
    for (lado, formas) in formas_por_no(a, dir, cache) {
        let malhas = formas.iter().map(|s| malha_da_forma(s, precisao, 0.35)).collect::<Result<Vec<_>, _>>().map_err(|e| format!("{}: {e}", lado.nome))?;
        let malha = juntar(&malhas).soldada();
        if malha.tris.is_empty() {
            continue;
        }
        let sementes = malha.componentes().iter().filter_map(|m| m.pos.first().copied()).collect();
        let volta = a.lugar(lado.comp).unwrap_or_default().inverse();
        v.push(Corpo { lado, malha, volta, sementes });
    }
    Ok(v)
}

/// Do lugar atual para o do quadro, em matriz 3x4 por linhas.
fn matriz(c: &Corpo, q: &Quadro) -> [f64; 12] {
    let p = q.lugares.get(&c.lado.comp).copied().unwrap_or_default().then(&c.volta);
    let (o, r) = (p.origin, p.rot);
    [r[0][0], r[1][0], r[2][0], o[0], r[0][1], r[1][1], r[2][1], o[1], r[0][2], r[1][2], r[2][2], o[2]]
}

/// O pior par de uma posição.
#[derive(Clone, Debug)]
pub struct Ponto {
    pub valor: f64,
    /// distância entre as malhas (mm); zero quando se tocam ou se atravessam
    pub folga: f64,
    /// volume comum (mm³); zero sem interferência
    pub comum: f64,
    /// pontos mais próximos, no mundo
    pub pontos: [V3; 2],
    pub a: Lado,
    pub b: Lado,
}

impl Ponto {
    /// Ordena do pior para o melhor: mais volume comum, depois menos folga.
    fn pior(&self, o: &Ponto) -> std::cmp::Ordering {
        o.comum.total_cmp(&self.comum).then(self.folga.total_cmp(&o.folga))
    }
}

/// Folga ao longo do curso, um ponto por quadro.
#[derive(Clone, Debug)]
pub struct Curva {
    pub pontos: Vec<Ponto>,
    /// índice do pior ponto
    pub critico: usize,
    /// quantos pares entraram na conta
    pub pares: usize,
}

/// Mede a folga em cada posição. `sem_junta` deixa de fora o par ligado por uma junta, que se toca de
/// propósito; os pares ignorados em Interferências também ficam de fora.
pub fn folga(a: &Assembly, dir: Option<&Path>, cache: &mut PartCache, r: &Receita, m: &Movimento, sem_junta: bool) -> Result<Curva, String> {
    let cs = corpos(a, dir, cache, r.precisao)?;
    let ligados: HashSet<(Id, Id)> = a.joints.iter().filter(|j| !j.suppressed).flat_map(|j| [(j.a.comp, j.b.comp), (j.b.comp, j.a.comp)]).collect();
    let relativo = |q: &Quadro, i: usize, j: usize| Some(q.lugares.get(&cs[i].lado.comp)?.inverse().then(q.lugares.get(&cs[j].lado.comp)?));
    let mut pares = vec![];
    for i in 0..cs.len() {
        for j in i + 1..cs.len() {
            let (la, lb) = (&cs[i].lado, &cs[j].lado);
            if (sem_junta && ligados.contains(&(la.comp, lb.comp))) || a.interf.ignorado(&la.chave, &lb.chave).is_some() {
                continue;
            }
            let primeiro = relativo(&m.quadros[0], i, j);
            // par que anda junto tem a mesma folga o curso inteiro
            if m.quadros.iter().any(|q| matches!((relativo(q, i, j), primeiro), (Some(x), Some(y)) if !igual(&x, &y))) {
                pares.push((i, j));
            }
        }
    }
    if pares.is_empty() {
        return Err("não há par para medir: as peças que se movem só têm vizinhas ligadas por junta ou ignoradas em Interferências".into());
    }
    let usados: HashSet<usize> = pares.iter().flat_map(|(i, j)| [*i, *j]).collect();
    let mut pontos = vec![];
    for q in &m.quadros {
        let lugar: HashMap<usize, (Malha, Bvh, [f64; 12])> = usados
            .iter()
            .map(|i| {
                let k = matriz(&cs[*i], q);
                let malha = cs[*i].malha.transformada(&k);
                let arvore = Bvh::nova(&malha);
                (*i, (malha, arvore, k))
            })
            .collect();
        let mut pior: Option<Ponto> = None;
        for (i, j) in &pares {
            let ((ma, ba, ka), (mb, bb, kb)) = (&lugar[i], &lugar[j]);
            let Some(d) = ba.distancia(bb) else { continue };
            let dentro = |c: &Corpo, k: &[f64; 12], o: &Bvh| c.sementes.iter().any(|p| o.contem(fenkra_solidos::fenkra_malha::cena::aplicar(k, *p)));
            let toca = d.distancia < 1e-9;
            let comum = if toca || dentro(&cs[*i], ka, bb) || dentro(&cs[*j], kb, ba) {
                booleana(ma, mb, OpMalha::Intersectar).map_err(|e| format!("{} × {}: {e}", cs[*i].lado.nome, cs[*j].lado.nome))?.volume().abs()
            } else {
                0.
            };
            let comum = if comum > TOL_PADRAO { comum } else { 0. };
            let p = Ponto { valor: q.valor, folga: if comum > 0. { 0. } else { d.distancia }, comum, pontos: d.pontos, a: cs[*i].lado.clone(), b: cs[*j].lado.clone() };
            if pior.as_ref().is_none_or(|x| p.pior(x).is_lt()) {
                pior = Some(p);
            }
        }
        pontos.extend(pior);
    }
    let critico = (0..pontos.len()).min_by(|x, y| pontos[*x].pior(&pontos[*y])).ok_or("as peças não têm malha para medir")?;
    Ok(Curva { pontos, critico, pares: pares.len() })
}

/// Envelope guardado na montagem: uma malha leve e a receita que a gerou.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Envelope {
    pub id: Id,
    pub nome: String,
    pub receita: Receita,
    /// malha no sistema da montagem, em texto (ver `fenkra_malha::embutir`)
    pub malha: String,
    /// quanto a amostragem pode errar (mm), fora a precisão da malha
    pub erro: f64,
    pub volume: f64,
    /// retrato do que gerou a malha (ver [`assinatura`])
    pub assinatura: String,
    #[serde(default = "sim")]
    pub visivel: bool,
}

fn sim() -> bool {
    true
}

impl Envelope {
    pub fn ler_malha(&self) -> Result<Malha, String> {
        embutir::de_texto(&self.malha).map_err(|e| e.to_string())
    }
}

/// Une as posições das peças que se movem. O id sai zero: quem grava é [`Assembly::gravar_envelope`].
pub fn envelope(a: &Assembly, dir: Option<&Path>, cache: &mut PartCache, r: &Receita, m: &Movimento, nome: &str) -> Result<Envelope, String> {
    let cs = corpos(a, dir, cache, r.precisao)?;
    let entra = |id: Id| m.moveis.contains(&id) && (r.pecas.is_empty() || r.pecas.contains(&id));
    let lista: Vec<(&Malha, Vec<[f64; 12]>)> = cs.iter().filter(|c| entra(c.lado.comp)).map(|c| (&c.malha, m.quadros.iter().map(|q| matriz(c, q)).collect())).collect();
    if lista.is_empty() {
        return Err("a peça escolhida não se move neste curso, está oculta ou não tem sólido".into());
    }
    let v = varrido::varrer(&lista).map_err(|e| e.to_string())?;
    Ok(Envelope { id: Id(0), nome: nome.into(), receita: r.clone(), malha: embutir::para_texto(&v.malha), erro: v.erro, volume: v.malha.volume(), assinatura: assinatura(a, dir, r, &mut Arquivos::default()), visivel: true })
}

impl Assembly {
    /// Grava o envelope; com o id de um que já existe, troca a malha dele e mantém nome e visibilidade.
    pub fn gravar_envelope(&mut self, mut e: Envelope) -> Id {
        if let Some(x) = self.envelopes.iter_mut().find(|x| x.id == e.id) {
            e.nome = x.nome.clone();
            e.visivel = x.visivel;
            *x = e;
            return x.id;
        }
        e.id = self.alloc();
        let id = e.id;
        self.envelopes.push(e);
        id
    }
}

/// Conteúdo dos arquivos das peças, lido de novo só quando a data ou o tamanho mudam.
#[derive(Default)]
pub struct Arquivos(HashMap<PathBuf, (Option<std::time::SystemTime>, u64, u64)>);

/// FNV-1a: a conta não muda entre versões do programa, ao contrário da tabela padrão da linguagem.
fn fnv(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325, |h, x| (h ^ u64::from(*x)).wrapping_mul(0x0100_0000_01b3))
}

impl Arquivos {
    pub(crate) fn retrato(&mut self, p: &Path) -> u64 {
        let Ok(m) = std::fs::metadata(p) else { return 0 };
        let chave = (m.modified().ok(), m.len());
        if let Some((t, n, h)) = self.0.get(p) {
            if (*t, *n) == chave {
                return *h;
            }
        }
        let h = std::fs::read(p).map_or(0, |b| fnv(&b));
        self.0.insert(p.to_path_buf(), (chave.0, chave.1, h));
        h
    }
}

/// Retrato do que decide o movimento: a receita, juntas, restrições, acoplamentos, o que está fixo e o
/// arquivo de cada peça. A posição das peças soltas fica de fora, porque é ela que muda no curso. O
/// arquivo de um subconjunto entra, mas não as peças de dentro dele.
pub fn assinatura(a: &Assembly, dir: Option<&Path>, r: &Receita, arq: &mut Arquivos) -> String {
    use std::fmt::Write;
    let mut s = format!("{r:?}");
    for j in &a.joints {
        // o giro acumulado anda com o mecanismo
        let _ = write!(s, "{:?}{:?}{:?}{:?}{:?}{:?}{:?}{:?}{:?}{:?}", j.id, j.kind, j.a, j.b, j.angle0, j.len0, j.zero, j.drive_angle, j.drive_len, (j.suppressed, j.limites));
    }
    for m in &a.mates {
        let _ = write!(s, "{:?}{:?}{:?}{:?}{:?}{:?}{:?}{:?}", m.id, m.kind, m.a, m.b, m.suppressed, m.sentido, m.lado_invertido, m.desloc);
    }
    let _ = write!(s, "{:?}{:?}{:?}{:?}", a.couplings, a.rigid, a.params, a.features);
    for n in &a.nodes {
        let arquivo = match &n.kind {
            NodeKind::Part { path } | NodeKind::SubAssembly { path } => Some((path, arq.retrato(&full_path(dir, path)))),
            NodeKind::Group => None,
        };
        let _ = write!(s, "{:?}{:?}{:?}", n.id, arquivo, n.fixed.then_some(n.placement));
    }
    format!("{:016x}", fnv(s.as_bytes()))
}

/// Retrato para a curva de folga: o de cima, mais o lugar das peças que não se movem no curso.
pub fn assinatura_da_folga(a: &Assembly, dir: Option<&Path>, r: &Receita, moveis: &[Id], arq: &mut Arquivos) -> String {
    let parados: Vec<_> = a.nodes.iter().filter(|n| !moveis.contains(&n.id)).map(|n| (n.id, n.placement, n.visible)).collect();
    format!("{}{:016x}", assinatura(a, dir, r, arq), fnv(format!("{parados:?}{:?}", a.interf).as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kin::{Faixa, JFrame, JRef, JointKind};
    use fenkra_core::{BoolOp, Document, Extent, Extrude, FeatureKind, OriginPlane, PlaneRef, Sketch, SketchData};

    fn bloco(l: [f64; 3]) -> Document {
        let mut d = Document::new("Bloco");
        let mut n = 7_200_000u64;
        let mut al = || {
            n += 1;
            Id(n)
        };
        let mut s = SketchData::default();
        s.add_rect(&mut al, [0., 0.], [l[0], l[1]], false);
        let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data: s }));
        d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind(l[2].to_string()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
        d
    }

    /// Trilho fixo longe do caminho, uma peça móvel presa a ele pela junta e uma parede fixa.
    fn cena(nome: &str, movel: [f64; 3], tipo: JointKind, eixo: V3, parede: Option<V3>) -> (Assembly, PathBuf, Id, Id) {
        let dir = std::env::temp_dir().join(format!("fenkra_varrido_{nome}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("m.fkp"), bloco(movel).to_json()).unwrap();
        std::fs::write(dir.join("b.fkp"), bloco([10., 10., 10.]).to_json()).unwrap();
        let mut a = Assembly::new("t");
        let em = |o: V3| Placement { origin: o, ..Default::default() };
        let peca = |a: &mut Assembly, n: &str, f: &str, o: V3| a.add_component(n, NodeKind::Part { path: f.into() }, em(o), None);
        let base = peca(&mut a, "Base", "b.fkp", [0., 0., -500.]);
        let m = peca(&mut a, "Móvel", "m.fkp", [0.; 3]);
        a.node_mut(base).unwrap().fixed = true;
        if let Some(o) = parede {
            let p = peca(&mut a, "Parede", "b.fkp", o);
            a.node_mut(p).unwrap().fixed = true;
        }
        let j = a.add_joint(tipo, JRef { comp: base, frame: JFrame::from_axis([0., 0., 500.], eixo) }, JRef { comp: m, frame: JFrame::from_axis([0.; 3], eixo) });
        (a, dir, j, m)
    }

    fn receita(junta: Id, grau: Grau, de: f64, ate: f64, posicoes: usize) -> Receita {
        Receita { junta, grau, de, ate, posicoes, precisao: 0.1, pecas: vec![] }
    }

    #[test]
    fn amostra_o_curso_sem_mexer_na_montagem() {
        let (a, dir, j, m) = cena("amostra", [10., 20., 30.], JointKind::Prismatic, [1., 0., 0.], None);
        let antes = a.clone();
        let mov = amostrar(&a, &receita(j, Grau::Curso, 0., 50., 6)).unwrap();
        assert_eq!(a, antes);
        assert_eq!((mov.quadros.len(), mov.moveis.clone(), mov.parou), (6, vec![m], None));
        // passos de 10 mm em X
        for (i, q) in mov.quadros.iter().enumerate() {
            assert!((q.lugares[&m].origin[0] - 10. * i as f64).abs() < 1e-3, "{:?}", q.lugares[&m].origin);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn para_no_limite_da_junta_e_diz_onde() {
        let (mut a, dir, j, _) = cena("limite", [10., 20., 30.], JointKind::Prismatic, [1., 0., 0.], None);
        *a.joints[0].limites.faixa_mut(Grau::Curso) = Faixa::nova(0., 30.);
        let mov = amostrar(&a, &receita(j, Grau::Curso, 0., 50., 6)).unwrap();
        // 0, 10, 20 e 30 cabem; 40 não
        assert_eq!(mov.quadros.len(), 4);
        assert!((mov.parou.unwrap() - 30.).abs() < 0.03);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn curso_ruim_diz_o_que_corrigir() {
        let (mut a, dir, j, m) = cena("ruim", [10., 20., 30.], JointKind::Prismatic, [1., 0., 0.], None);
        let erro = |a: &Assembly, r: &Receita| amostrar(a, r).unwrap_err();
        assert!(erro(&a, &receita(j, Grau::Curso, 5., 5., 6)).contains("curso é zero"));
        assert!(erro(&a, &receita(j, Grau::Curso, 0., 5., 2)).contains("posições"));
        assert!(erro(&a, &receita(j, Grau::Giro, 0., 5., 6)).contains("não tem este movimento"));
        assert!(erro(&a, &receita(Id(999), Grau::Curso, 0., 5., 6)).contains("não existe mais"));
        a.node_mut(m).unwrap().fixed = true;
        assert!(!erro(&a, &receita(j, Grau::Curso, 0., 5., 6)).is_empty());
        a.node_mut(m).unwrap().fixed = false;
        a.joints[0].drive_len = Some("10*t".into());
        assert!(erro(&a, &receita(j, Grau::Curso, 0., 5., 6)).contains("comando gravado"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn envelope_da_corredica_tem_a_caixa_da_conta() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        // 10 x 20 x 30 correndo 50 em X: caixa de 0 a 60, 0 a 20, 0 a 30 e 36000 mm³
        let (mut a, dir, j, _) = cena("reta", [10., 20., 30.], JointKind::Prismatic, [1., 0., 0.], None);
        let r = receita(j, Grau::Curso, 0., 50., 6);
        let mov = amostrar(&a, &r).unwrap();
        let e = envelope(&a, Some(&dir), &mut PartCache::default(), &r, &mov, "Envelope").unwrap();
        assert!((e.volume - 36000.).abs() < 1., "{}", e.volume);
        let (lo, hi) = e.ler_malha().unwrap().caixa().unwrap();
        assert!(norm(lo) < 1e-2 && norm(sub(hi, [60., 20., 30.])) < 1e-2, "{lo:?} {hi:?}");
        // salvar e abrir guardam a malha e a receita
        let id = a.gravar_envelope(e);
        let b = Assembly::from_json(&a.to_json()).unwrap();
        assert_eq!(b.envelopes, a.envelopes);
        let velho = &b.envelopes[0];
        assert_eq!(assinatura(&b, Some(&dir), &velho.receita, &mut Arquivos::default()), velho.assinatura, "abrir não deixa o envelope velho");
        // atualizar troca a malha e mantém o nome
        let mut novo = velho.clone();
        novo.nome = "outro".into();
        novo.volume = 1.;
        assert_eq!(a.gravar_envelope(novo), id);
        assert_eq!((a.envelopes.len(), a.envelopes[0].nome.as_str(), a.envelopes[0].volume), (1, "Envelope", 1.));
        // andar com o mecanismo não o deixa velho; mudar a peça deixa
        kin::levar_a(&mut a, j, Grau::Curso, 20.);
        assert_eq!(assinatura(&a, Some(&dir), &r, &mut Arquivos::default()), a.envelopes[0].assinatura);
        std::fs::write(dir.join("m.fkp"), bloco([12., 20., 30.]).to_json()).unwrap();
        assert_ne!(assinatura(&a, Some(&dir), &r, &mut Arquivos::default()), a.envelopes[0].assinatura);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn envelope_da_barra_girando_nao_depende_de_onde_ela_esta() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        // barra de 100 x 10 girando 90° no canto: X de -10 a 100, Y de 0 a raiz(100² + 10²) = 100,4988
        let (mut a, dir, j, _) = cena("giro", [100., 10., 5.], JointKind::Revolute, [0., 0., 1.], None);
        let r = receita(j, Grau::Giro, 0., 90., 46);
        for partida in [0., 60.] {
            kin::levar_a(&mut a, j, Grau::Giro, partida);
            let mov = amostrar(&a, &r).unwrap();
            let e = envelope(&a, Some(&dir), &mut PartCache::default(), &r, &mov, "E").unwrap();
            let (lo, hi) = e.ler_malha().unwrap().caixa().unwrap();
            let certo = [-10., 0., 0., 100., 10100f64.sqrt(), 5.];
            for (x, y) in lo.iter().chain(&hi).zip(certo) {
                assert!((x - y).abs() < 0.05, "partida {partida}: {lo:?} {hi:?}");
            }
            // flecha de 2°: R (1 - cos 1°) = 0,0153 mm
            assert!((e.erro - 0.0153).abs() < 2e-3, "{}", e.erro);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn folga_cai_em_linha_reta_e_o_critico_e_o_fim() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        // a peça de 10 anda de 0 a 50; a parede começa em x = 65: folga = 65 - 10 - curso, de 55 a 5
        let (a, dir, j, m) = cena("folga", [10., 20., 30.], JointKind::Prismatic, [1., 0., 0.], Some([65., 5., 5.]));
        let r = receita(j, Grau::Curso, 0., 50., 11);
        let mov = amostrar(&a, &r).unwrap();
        let c = folga(&a, Some(&dir), &mut PartCache::default(), &r, &mov, true).unwrap();
        assert_eq!((c.pontos.len(), c.critico, c.pares), (11, 10, 1), "a base é ligada pela junta e fica de fora");
        for p in &c.pontos {
            assert!((p.folga - (55. - p.valor)).abs() < 1e-3 && p.comum == 0., "{} em {}", p.folga, p.valor);
        }
        let k = &c.pontos[10];
        assert_eq!(k.a.comp, m);
        assert!((k.pontos[0][0] - 60.).abs() < 1e-2 && (k.pontos[1][0] - 65.).abs() < 1e-2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn passar_por_dentro_mostra_o_volume_comum_e_ignorar_tira_o_par() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        // parede de 10 x 10 x 10 em x = 40, por dentro da seção de 20 x 30: com curso 40 a peça ocupa
        // x de 40 a 50 e a cobre inteira, 1000 mm³
        let (mut a, dir, j, m) = cena("choque", [10., 20., 30.], JointKind::Prismatic, [1., 0., 0.], Some([40., 5., 5.]));
        let r = receita(j, Grau::Curso, 0., 50., 11);
        let mov = amostrar(&a, &r).unwrap();
        let c = folga(&a, Some(&dir), &mut PartCache::default(), &r, &mov, true).unwrap();
        let k = &c.pontos[c.critico];
        assert!((k.valor - 40.).abs() < 0.03 && k.folga == 0., "{k:?}");
        assert!((k.comum - 1000.).abs() < 1., "{}", k.comum);
        let parede = a.nodes.last().unwrap().id;
        a.interf.ignorar(&m.0.to_string(), &parede.0.to_string(), "prensado");
        assert!(folga(&a, Some(&dir), &mut PartCache::default(), &r, &mov, true).unwrap_err().contains("não há par"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
