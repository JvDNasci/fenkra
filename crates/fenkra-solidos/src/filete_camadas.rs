// SPDX-License-Identifier: LGPL-2.1-or-later
//! Filete em camadas (ADR 0156) e a conferência de todo filete (ADR 0165).
//!
//! O caminho de sempre vem primeiro. O que ele devolve passa por uma conferência (`filete_conferir` do
//! kernel): casco fechado, volume de acordo com a conta local, raio pedido e tangência. Se falha ou não
//! confere, vêm as camadas: faces divididas unidas só no caminho do filete, a peça toda preparada (faces
//! iguais unidas, arestas minúsculas fora, tolerâncias refeitas), outra ordem das arestas, uma aresta por
//! vez, a seção exata entre as duas faces e, por último, um raio um fio menor. Cada uma passa pela mesma
//! conferência, e quem chama recebe a frase que diz o que foi feito. Quando nenhuma serve, o resultado que
//! não conferiu só segue com aviso.

use super::*;
use fenkra_kernel::KResult;

/// Arestas menores que isto saem na preparação (mm).
const MINIMA: f64 = 1e-3;
/// Raio aproximado por dentro: 0,01% menor.
const FIO: f64 = 0.9999;
/// Acima disto, procurar a aresta que não aceita o raio custaria um filete por aresta à toa.
const MAX_MOTIVO: usize = 8;

// Os avisos são frases inteiras, sem número no meio: a interface traduz pelo texto (`i18n.rs`).
pub const AVISO_EMENDAS: &str = "as faces divididas no caminho do filete foram unidas antes, sem mudar a forma da peça";
pub const AVISO_PREPARADA: &str = "a peça foi ajustada para o filete caber: faces iguais unidas e tolerâncias refeitas, sem mudar a forma";
pub const AVISO_ORDEM: &str = "o filete só saiu com as arestas em outra ordem: confira os cantos";
pub const AVISO_EXATA: &str = "o filete foi construído pela seção exata entre as faces: confira os cantos";
pub const AVISO_UMA_A_UMA: &str = "o filete foi feito uma aresta por vez: confira os cantos";
pub const AVISO_BORDA: &str = "o filete chega à borda da peça e foi aparado nela: confira a borda";
pub const AVISO_FIO: &str = "o raio exato não fechou; foi usado um raio 0,01% menor";
pub const AVISO_LADO: &str = "entre estas faces a esfera só cabe do outro lado: volte para o lado automático";
pub const AVISO_MEIO: &str = "Experimental: as faces entre as duas escolhidas saíram e o vão foi preenchido; confira a forma";
pub const AVISO_VAZIO: &str = "Experimental: filete de esfera que rola entre as duas faces; confira se não ficou vazio por baixo dele";

/// O que a conferência acha de errado num filete.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Defeito {
    Aberto,
    Invalido,
    NadaMudou,
    Volume,
    Raio,
    Tangencia,
    Sobra,
    /// a própria conferência falhou: não dá para dizer que o filete está certo
    SemConferencia,
}

impl Defeito {
    pub const TODOS: [Defeito; 8] =
        [Defeito::Aberto, Defeito::Invalido, Defeito::NadaMudou, Defeito::Volume, Defeito::Raio, Defeito::Tangencia, Defeito::Sobra, Defeito::SemConferencia];

    fn do_kernel(c: i32) -> Option<Self> {
        Some(match c {
            0 => return None,
            1 => Defeito::Aberto,
            2 => Defeito::Invalido,
            3 => Defeito::NadaMudou,
            4 => Defeito::Volume,
            5 => Defeito::Raio,
            6 => Defeito::Tangencia,
            7 => Defeito::Sobra,
            _ => Defeito::SemConferencia,
        })
    }

    /// Com estes não há peça que sirva: o comando dá erro em vez de aviso.
    pub fn grave(self) -> bool {
        matches!(self, Defeito::Aberto | Defeito::NadaMudou)
    }

    pub fn texto(self) -> &'static str {
        match self {
            Defeito::Aberto => "o filete deixou a peça aberta: mude o raio ou as arestas",
            Defeito::Invalido => "o filete deixou uma face com defeito: confira a peça ou mude o raio",
            Defeito::NadaMudou => "o filete não mudou a peça: confira as arestas escolhidas",
            Defeito::Volume => "o volume que o filete mudou não bate com a conta do raio: confira a peça ou mude o raio",
            Defeito::Raio => "uma parte do filete não tem o raio pedido: confira os cantos ou mude o raio",
            Defeito::Tangencia => "o filete não encosta liso nas faces vizinhas: confira as bordas ou mude o raio",
            Defeito::Sobra => "o filete deixou material para fora da face vizinha: confira a borda ou mude o raio",
            Defeito::SemConferencia => "não foi possível conferir o filete: confira a peça",
        }
    }
}

/// Raio e arestas de um filete, para a conferência. `raios`: o menor e o maior (iguais no raio constante).
/// `livre`: aceita remendo em qualquer canto, para quando não se sabe quais arestas entraram.
#[derive(Clone, Copy)]
pub(crate) struct Pedido<'a> {
    pub raios: [f64; 2],
    pub mids: &'a [[f64; 3]],
    pub tol: f64,
    pub livre: bool,
}

impl<'a> Pedido<'a> {
    pub fn constante(r: f64, mids: &'a [[f64; 3]], tol: f64) -> Self {
        Pedido { raios: [r, r], mids, tol, livre: false }
    }
}

/// Defeito de `depois` como filete de `antes`; `None` quando confere.
pub(crate) fn defeito(antes: &Shape, depois: &Shape, p: &Pedido) -> Option<Defeito> {
    match antes.filete_conferir(depois, p.raios[0], p.raios[1], p.mids, p.tol, p.livre) {
        Ok(c) => Defeito::do_kernel(c),
        Err(_) => Some(Defeito::SemConferencia),
    }
}

/// Confere um filete de raio constante nas arestas de pontos médios `mids`.
pub fn conferir(antes: &Shape, depois: &Shape, r: f64, mids: &[[f64; 3]]) -> Option<Defeito> {
    defeito(antes, depois, &Pedido::constante(r, mids, tolerancia(antes)))
}

/// Distância até a qual um ponto médio ainda acha a aresta dele.
fn tolerancia(b: &Shape) -> f64 {
    b.bbox().map_or(1., |(a, c)| geo3d::dist(a, c) * 0.05).max(1.)
}

type Peca = (Shape, Vec<i32>);

/// Sólido válido, de volume positivo, e que confere como filete de raio `r` nas arestas `mids` de `antes`.
fn serve(antes: &Shape, s: &Shape, r: f64, mids: &[[f64; 3]], tol: f64) -> bool {
    s.mass().volume > 0. && defeito(antes, s, &Pedido::constante(r, mids, tol)).is_none() && s.is_valid()
}

/// As mesmas arestas em outra versão da peça: a que passa por cada ponto. `None` se alguma sumiu.
fn mesmas_arestas(s: &Shape, mids: &[[f64; 3]]) -> Option<Vec<[f64; 3]>> {
    let topo = s.topology().ok()?;
    let mut achadas = mids
        .iter()
        .map(|p| match s.edges_through(*p, MINIMA).ok()?[..] {
            [e] => Some(e),
            _ => None,
        })
        .collect::<Option<Vec<usize>>>()?;
    // duas escolhidas podem ter virado uma só
    let mut vistas = std::collections::HashSet::new();
    achadas.retain(|e| vistas.insert(*e));
    achadas.into_iter().map(|e| topo.edge_mids.get(e).copied()).collect()
}

fn todas(b: &Shape, r: f64, mids: &[[f64; 3]], tol: f64, tags: &[i32]) -> Option<Peca> {
    b.edges_tagged(r, mids, tol, false, tags).ok().filter(|(s, _)| serve(b, s, r, mids, tol))
}

/// A seção exata na aresta que passa por `p`, quando as duas faces dela só se encontram ali. O último valor
/// é o caminho do kernel (3 = aparada na borda). Erro com o motivo, vazio quando o caso não é este.
fn exata(b: &Shape, r: f64, p: [f64; 3], tags: &[i32]) -> Result<(Shape, Vec<i32>, i32), String> {
    let nada = String::new;
    let topo = b.topology().map_err(|_| nada())?;
    let [e] = b.edges_through(p, MINIMA).map_err(|_| nada())?[..] else { return Err(nada()) };
    let [x, y] = *topo.edge_faces.get(e).ok_or_else(nada)?;
    if x == y || x == fenkra_kernel::NO_FACE || y == fenkra_kernel::NO_FACE {
        return Err(nada());
    }
    if topo.edge_faces.iter().filter(|f| **f == [x, y] || **f == [y, x]).count() != 1 {
        return Err(nada());
    }
    let ponto = |i: u32| topo.faces.get(i as usize).map(|f| f.point).ok_or_else(nada);
    b.filete_faces_tagged(ponto(x)?, ponto(y)?, r, 0, tags).map_err(|e| e.0)
}

/// Uma aresta por vez, da peça de agora para a próxima; onde o kernel falha, a seção exata. Devolve também
/// o aviso do caminho usado.
fn uma_a_uma(b: &Shape, r: f64, mids: &[[f64; 3]], tol: f64, tags: &[i32]) -> Option<(Peca, &'static str)> {
    let (mut s, mut t, mut aviso) = (b.clone(), tags.to_vec(), AVISO_UMA_A_UMA);
    for p in mids {
        // se ela já saiu com a vizinha tangente, este caminho para aqui
        let m = mesmas_arestas(&s, std::slice::from_ref(p))?;
        (s, t) = match todas(&s, r, &m, tol, &t) {
            Some(x) => x,
            None => {
                let (x, tx, como) = exata(&s, r, m[0], &t).ok().filter(|(x, _, _)| serve(&s, x, r, &m, tol))?;
                if aviso != AVISO_BORDA {
                    aviso = if como == 3 { AVISO_BORDA } else { AVISO_EXATA };
                }
                (x, tx)
            }
        };
    }
    Some(((s, t), aviso))
}

/// Outros caminhos para um filete de raio constante que falhou ou não conferiu. Devolve a peça, as
/// etiquetas e o aviso.
pub(crate) fn insistir(b: &Shape, r: f64, mids: &[[f64; 3]], tol: f64, tags: &[i32]) -> Option<(Shape, Vec<i32>, String)> {
    if r <= 0. || mids.is_empty() {
        return None;
    }
    let v0 = b.mass().volume;
    // unir faces não pode mudar a peça: mesmo volume
    let igual = |x: KResult<Peca>| x.ok().filter(|(p, _)| (p.mass().volume - v0).abs() <= 1e-6 * v0.abs()).and_then(|(p, t)| mesmas_arestas(&p, mids).map(|m| (p, t, m)));
    if let Some((s, t)) = igual(b.filete_unir_emendas_tagged(mids, tol, tags)).and_then(|(p, t, m)| todas(&p, r, &m, tol, &t)) {
        return Some((s, t, AVISO_EMENDAS.into()));
    }
    let preparada = igual(b.filete_preparar_tagged(MINIMA, tags));
    if let Some((s, t)) = preparada.as_ref().and_then(|(p, t, m)| todas(p, r, m, tol, t)) {
        return Some((s, t, AVISO_PREPARADA.into()));
    }
    if mids.len() > 1 {
        let inverso: Vec<[f64; 3]> = mids.iter().rev().copied().collect();
        if let Some((s, t)) = todas(b, r, &inverso, tol, tags) {
            return Some((s, t, AVISO_ORDEM.into()));
        }
    }
    if let Some(((s, t), aviso)) = uma_a_uma(b, r, mids, tol, tags) {
        return Some((s, t, aviso.into()));
    }
    let menor = todas(b, r * FIO, mids, tol, tags).or_else(|| preparada.as_ref().and_then(|(p, t, m)| todas(p, r * FIO, m, tol, t)));
    menor.map(|(s, t)| (s, t, AVISO_FIO.into()))
}

/// A porta por onde todo filete passa. `primeiro` é o resultado do caminho de sempre: se confere, segue sem
/// aviso. Se falhou ou não confere, com `camadas` vêm os outros caminhos (só raio constante com arestas
/// escolhidas). Nenhum serviu: o que falhou continua erro, e o que não conferiu segue com o aviso do defeito
/// ou, se for grave, vira erro.
pub(crate) fn aceitar(b: &Shape, primeiro: KResult<Peca>, p: &Pedido, camadas: bool, tags: &[i32]) -> KResult<(Shape, Vec<i32>, Option<String>)> {
    let ruim = match primeiro {
        Ok((s, t)) => match defeito(b, &s, p) {
            None => return Ok((s, t, None)),
            Some(d) => Ok((s, t, d)),
        },
        Err(e) => Err(e),
    };
    if camadas {
        if let Some((s, t, a)) = insistir(b, p.raios[1], p.mids, p.tol, tags) {
            return Ok((s, t, Some(a)));
        }
    }
    match ruim {
        Ok((_, _, d)) if d.grave() => Err(KernelError(d.texto().into())),
        Ok((s, t, d)) => Ok((s, t, Some(d.texto().into()))),
        Err(e) => Err(e),
    }
}

/// Filete de quem não tem onde mostrar aviso (chapa, edição direta): o que não confere vira erro.
pub(crate) fn sem_aviso(b: &Shape, r: f64, mids: &[[f64; 3]], tol: f64, tags: &[i32]) -> KResult<Peca> {
    let (s, t) = b.edges_tagged(r, mids, tol, false, tags)?;
    match defeito(b, &s, &Pedido::constante(r, mids, tol)) {
        None => Ok((s, t)),
        Some(d) => Err(KernelError(d.texto().into())),
    }
}

/// Maior raio, abaixo de `v`, que sai e confere nas mesmas arestas. Numa aresta só, a seção exata também
/// conta: é ela que resolve o pino encostado na borda.
pub(crate) fn maior_raio(b: &Shape, v: f64, mids: &[[f64; 3]], tol: f64, tags: &[i32]) -> Option<f64> {
    arestas::max_that_fits(v, |r| {
        todas(b, r, mids, tol, tags).is_some() || matches!(mids, [p] if exata(b, r, *p, tags).is_ok_and(|(s, _, _)| serve(b, &s, r, mids, tol)))
    })
}

/// Idem, na aresta comum das duas faces.
pub(crate) fn maior_entre_faces(b: &Shape, a: [f64; 3], c: [f64; 3], v: f64, tags: &[i32]) -> Option<f64> {
    let (mids, tol) = (arestas_comuns(b, a, c), tolerancia(b));
    arestas::max_that_fits(v, |r| b.face_face_fillet_tagged(a, c, r, tags).is_ok_and(|(s, _)| serve(b, &s, r, &mids, tol)))
}

/// Qual das arestas não aceita o raio e por quê, para o fim da mensagem de erro. Vazio quando a seção exata
/// não tem o que dizer.
pub(crate) fn motivo(b: &Shape, r: f64, mids: &[[f64; 3]], tol: f64, tags: &[i32]) -> String {
    if mids.len() > MAX_MOTIVO {
        return String::new();
    }
    for p in mids {
        if todas(b, r, std::slice::from_ref(p), tol, tags).is_some() {
            continue;
        }
        if let Err(m) = exata(b, r, *p, tags) {
            if !m.is_empty() {
                return format!("; na aresta que passa por ({:.2}, {:.2}, {:.2}): {m}", p[0], p[1], p[2]);
            }
        }
    }
    String::new()
}

/// Pontos médios das arestas que as duas faces dividem.
pub(crate) fn arestas_comuns(b: &Shape, a: [f64; 3], c: [f64; 3]) -> Vec<[f64; 3]> {
    let (Ok(topo), Ok(Some(i)), Ok(Some(j))) = (b.topology(), b.face_index(a, 1.), b.face_index(c, 1.)) else { return vec![] };
    let par = [i as u32, j as u32];
    topo.edge_faces.iter().zip(&topo.edge_mids).filter(|(f, _)| **f == par || **f == [par[1], par[0]]).map(|(_, m)| *m).collect()
}

/// Filete entre duas faces. Com aresta comum, o do kernel primeiro; sem ela, a esfera que rola entre as
/// duas. `lado`: 0 automático, 1 só o que soma material, 2 só o que tira. No erro, `true` diz que o filete
/// da aresta comum falhou, e então vale procurar o maior raio que cabe.
pub(crate) fn entre_faces(b: &Shape, a: [f64; 3], c: [f64; 3], r: f64, lado: u8, tags: &[i32]) -> Result<(Shape, Vec<i32>, Option<String>), (String, bool)> {
    let v0 = b.mass().volume;
    let tol = tolerancia(b);
    match b.face_face_fillet_tagged(a, c, r, tags) {
        Ok((s, out)) => {
            let soma = s.mass().volume > v0;
            if (lado == 1 && !soma) || (lado == 2 && soma) {
                return Err((AVISO_LADO.into(), false));
            }
            let mids = arestas_comuns(b, a, c);
            aceitar(b, Ok((s, out)), &Pedido::constante(r, &mids, tol), true, tags).map_err(|e| (e.0, true))
        }
        Err(e) => {
            let vizinhas = !e.0.contains("não se encontram");
            match b.filete_faces_tagged(a, c, r, lado, tags) {
                Ok((s, out, como)) if s.is_valid() && s.mass().volume > 0. => {
                    let mids = if vizinhas { arestas_comuns(b, a, c) } else { vec![] };
                    // na seção varrida entre faces separadas o arco pode ficar com vazio por baixo: as faces
                    // de costas para as originais são esperadas, e o aviso já diz
                    let p = Pedido { livre: !vizinhas && como != 1, ..Pedido::constante(r, &mids, tol) };
                    match defeito(b, &s, &p) {
                        Some(d) if d.grave() || vizinhas => return Err((if vizinhas { e.0 } else { d.texto().into() }, vizinhas)),
                        Some(d) => return Ok((s, out, Some(d.texto().into()))),
                        None => {}
                    }
                    let aviso = match (vizinhas, como) {
                        (_, 3) => AVISO_BORDA,
                        (true, _) => AVISO_EXATA,
                        (false, 1) => AVISO_MEIO,
                        _ => AVISO_VAZIO,
                    };
                    Ok((s, out, Some(aviso.into())))
                }
                _ if vizinhas => Err((e.0, true)),
                Ok(_) => Err((Defeito::Invalido.texto().into(), false)),
                Err(e) => Err((e.0, false)),
            }
        }
    }
}

/// O filete sem documento, para o banco de casos: com `camadas` falso, só o caminho de sempre, já conferido.
pub fn por_arestas(b: &Shape, r: f64, mids: &[[f64; 3]], camadas: bool) -> Result<(Shape, Option<String>), String> {
    let tags = vec![0; b.face_count() as usize];
    aceitar_de(b, b.edges_tagged(r, mids, tolerancia(b), false, &tags).map(|(s, _)| s), r, mids, camadas)
}

/// Como `por_arestas`, com o resultado do primeiro caminho dado por quem chama: é por aqui que um teste
/// entrega um filete errado de propósito.
pub fn aceitar_de(b: &Shape, primeiro: Result<Shape, KernelError>, r: f64, mids: &[[f64; 3]], camadas: bool) -> Result<(Shape, Option<String>), String> {
    let tags = vec![0; b.face_count() as usize];
    let primeiro = primeiro.map(|s| {
        let n = s.face_count() as usize;
        (s, vec![0; n])
    });
    aceitar(b, primeiro, &Pedido::constante(r, mids, tolerancia(b)), camadas, &tags).map(|(s, _, a)| (s, a)).map_err(|e| e.0)
}

/// O filete entre duas faces, para o banco de casos.
pub fn por_faces(b: &Shape, a: [f64; 3], c: [f64; 3], r: f64, camadas: bool) -> Result<(Shape, Option<String>), String> {
    let tags = vec![0; b.face_count() as usize];
    if camadas {
        entre_faces(b, a, c, r, 0, &tags).map(|(s, _, a)| (s, a)).map_err(|e| e.0)
    } else {
        b.face_face_fillet_tagged(a, c, r, &tags).map(|(s, _)| (s, None)).map_err(|e| e.0)
    }
}
