// SPDX-License-Identifier: LGPL-2.1-or-later
//! Fileira de prendedores sobre uma face plana ou curva (B621, ADR 0122).
//!
//! A pessoa escolhe a face de apoio e uma guia (aresta, cadeia de arestas ou curva da peça); a fileira
//! guarda só a regra: passo ou quantidade, distância da guia, folga nas pontas, quantas linhas e que
//! prendedor. [`sincronizar`] refaz o resto quando algo muda:
//!
//! 1. **posição**: anda na guia pelo comprimento de arco e, de cada ponto, anda *sobre a face* a
//!    distância pedida ([`andar`]). Na face curva a distância é a do arco, não a da corda;
//! 2. **eixo**: a normal da face naquele ponto;
//! 3. **pega**: a reta do eixo atravessa as peças; o bloco encostado na face diz a espessura, e ela diz
//!    o comprimento (as mesmas regras da biblioteca que os outros comandos usam);
//! 4. **peças**: cada prendedor é um componente comum, preso ao da face por uma transformação, sem
//!    restrição e sem incógnita no solucionador. Todos os iguais usam um arquivo só, logo uma malha só;
//! 5. **furos**: uma série de furos comum ([`crate::furos`]), com o eixo `Fileira`. Cada peça recebe um
//!    comando de furo por diâmetro e boca, com todos os centros dentro.
//!
//! A medida usa a forma das peças *sem* os furos da montagem: com eles o eixo cairia no próprio furo.
//! Cada posição tem uma chave (linha, posição). Trocar o tipo ou o diâmetro mantém as chaves, os ids dos
//! componentes e as exceções (pular ou trocar um só).
//!
//! Os mínimos de borda e de passo são regra prática editável: só avisam, nunca mudam a fileira.

use crate::fixadores::{arquivo_fixador, comprimento_da_serie, num, orientado, pilhas_pedidas, OpcoesFixadores, GRUPO};
use crate::load::{full_path, LoadedPart, PartCache};
use crate::pilhas::{bloco_da_pega, trechos_da_forma, ItemPilha, Trecho, VAO_PADRAO};
use crate::releitura::{self, Viva};
use crate::*;
use fenkra_core::{Extent, Hole, HoleKind, PartType, PointRef};
use fenkra_kernel::Shape;
use fenkra_solidos::biblioteca::{pino_colar_pela_pega, rebite_pela_pega, Biblioteca, Familia, Tamanho, TipoFixador, SOBRA_REBITE};
use std::path::{Path, PathBuf};

#[path = "fileira_confere.rs"]
mod confere;
#[path = "fileira_estacoes.rs"]
mod estacoes;
use estacoes::Lugar;
pub use estacoes::{rotulo, Acesso, AcaoGrupo, AlvoEstacao, AlvoGrupo, Estacao, Estagio, Grupo, GuiaExtra, SegundaBorda, LINHAS_POR_GUIA, PILOTO_SUGERIDO};

/// A partir de quantos componentes a fileira usa a malha mais grossa, no modo automático.
pub const LIMITE_LEVE: usize = 200;
/// Passo mínimo na linha, em diâmetros (regra prática, ver `docs/arquitetura/procedencia.md`).
pub const PASSO_MINIMO: f64 = 3.;
/// Distância mínima entre linhas, em diâmetros (regra prática).
pub const ENTRE_LINHAS_MINIMO: f64 = 2.5;
/// Distância mínima do centro à borda, em diâmetros (regra prática): cabeça saliente e embutida.
pub const BORDA_MINIMA: [f64; 2] = [2., 2.5];
/// Dois trechos de guia se tocam até esta distância (mm).
const TOL_JUNTA: f64 = 0.01;
/// Teto de prendedores de uma fileira: protege de um passo digitado pela metade (0,1 em vez de 10).
const MAXIMO: usize = 5000;

fn sim() -> bool {
    true
}
fn zero(v: &f64) -> bool {
    *v == 0.
}
fn trecho_zero(v: &u16) -> bool {
    *v == 0
}
fn estagio_final(e: &Estagio) -> bool {
    *e == Estagio::Final
}
fn vao_padrao() -> f64 {
    VAO_PADRAO
}
fn passo_minimo() -> f64 {
    PASSO_MINIMO
}
fn entre_minimo() -> f64 {
    ENTRE_LINHAS_MINIMO
}

/// O que a fileira segue.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum Guia {
    /// uma aresta da peça, ou várias que se tocam pelas pontas: um ponto de cada e como reencontrá-la
    Arestas(Vec<(V3, Viva)>),
    /// curva 3D ou sketch da própria peça, projetado na face
    Curva { feature: Id },
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum Divisao {
    /// distância entre vizinhos ao longo da guia, em mm; `centrar` divide a sobra pelas duas pontas
    Passo { passo: String, centrar: bool },
    /// tantos por linha, igualmente espaçados entre as folgas das pontas
    Quantidade { n: String },
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum Acao {
    Pular,
    Trocar { familia: String, tamanho: String },
}

/// O que um prendedor da fileira tem de diferente dos outros.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Excecao {
    pub linha: u16,
    pub pos: u16,
    pub acao: Acao,
}

/// Quando a fileira usa a malha mais grossa de cada prendedor.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Leve {
    #[default]
    Auto,
    Sempre,
    Nunca,
}

/// Material atravessado, contado do apoio da cabeça para a ponta.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct TrechoPonto {
    pub comp: Id,
    pub ini: f64,
    pub fim: f64,
    /// distância até a mesma peça aparecer de novo na reta; 0 = não aparece, e o furo pode ser passante
    #[serde(default)]
    pub livre: f64,
}

/// Um prendedor calculado, no sistema da peça da face.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct PontoFileira {
    pub linha: u16,
    pub pos: u16,
    /// apoio da cabeça na peça
    pub p: V3,
    /// sentido da cabeça para a ponta
    pub dir: V3,
    pub trechos: Vec<TrechoPonto>,
    pub familia: String,
    pub tamanho: String,
    pub comprimento: f64,
    /// diâmetro nominal do corpo e do furo
    pub corpo: f64,
    pub furo: f64,
    /// furo piloto; 0 quando nenhuma peça está nesse estágio
    #[serde(default, skip_serializing_if = "zero")]
    pub piloto: f64,
    /// trecho entre estações e, se for o caso, a estação em que está
    #[serde(default, skip_serializing_if = "trecho_zero")]
    pub trecho: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estacao: Option<u16>,
    /// diâmetro e ângulo do cone da cabeça embutida
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cone: Option<[f64; 2]>,
}

impl PontoFileira {
    pub fn pega(&self) -> f64 {
        self.trechos.last().map_or(0., |t| t.fim)
    }
}

/// Um componente da fileira. `item` 0 é o prendedor; os outros são arruelas e porca.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Instancia {
    pub linha: u16,
    pub pos: u16,
    pub item: u8,
    pub id: Id,
    /// posição em relação à peça da face
    pub local: Placement,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Aviso {
    pub erro: bool,
    pub texto: String,
    /// prendedores a que se refere
    #[serde(default)]
    pub pontos: Vec<(u16, u16)>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Fileira {
    pub id: Id,
    pub nome: String,
    /// peça da face de apoio e da guia: a fileira anda com ela
    pub comp: Id,
    /// ponto clicado na face de apoio, no sistema da peça, e como reencontrá-la
    pub apoio: V3,
    pub viva_apoio: Viva,
    pub guia: Guia,
    /// distância da guia à primeira linha (mm)
    pub distancia: String,
    /// na guia por curva, põe a fileira do outro lado dela
    #[serde(default)]
    pub outro_lado: bool,
    pub divisao: Divisao,
    /// folga no começo e no fim da guia (mm)
    pub folga_ini: String,
    pub folga_fim: String,
    pub linhas: String,
    /// distância entre linhas (mm)
    pub entre_linhas: String,
    /// linhas pares deslocadas meio passo
    #[serde(default)]
    pub alternada: bool,
    pub familia: String,
    pub tamanho: String,
    /// comprimento preso; `None` sai da espessura
    #[serde(default)]
    pub comprimento: Option<f64>,
    /// a cabeça fica do outro lado do conjunto, e a ponta sai pela face escolhida
    #[serde(default)]
    pub cabeca_oposta: bool,
    /// arruelas e porca, só para parafuso
    #[serde(default)]
    pub superior: Vec<ItemPilha>,
    #[serde(default)]
    pub inferior: Vec<ItemPilha>,
    #[serde(default = "sim")]
    pub furar: bool,
    /// 0 justo, 1 médio, 2 folgado, dentro da faixa do prendedor
    #[serde(default)]
    pub folga: u8,
    /// diâmetro de furo dado à mão; vazio segue a folga
    #[serde(default)]
    pub furo: String,
    /// maior vão de ar dentro da pega (mm)
    #[serde(default = "vao_padrao")]
    pub vao: f64,
    #[serde(default)]
    pub excecoes: Vec<Excecao>,
    /// mínimos que só avisam, em diâmetros; borda vazia usa a regra da cabeça
    #[serde(default)]
    pub min_borda: Option<f64>,
    #[serde(default = "passo_minimo")]
    pub min_passo: f64,
    #[serde(default = "entre_minimo")]
    pub min_entre: f64,
    #[serde(default)]
    pub leve: Leve,
    /// peças em que a pessoa isolou o furo: a fileira não fura mais
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sem_furo: Vec<Id>,
    /// estágio dos furos, e as peças que fogem dele
    #[serde(default, skip_serializing_if = "estagio_final")]
    pub estagio: Estagio,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub estagio_pecas: Vec<(Id, Estagio)>,
    /// diâmetro do piloto; vazio usa o sugerido
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub piloto: String,
    /// outras guias da mesma face, cada uma com as suas linhas
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guias_extras: Vec<GuiaExtra>,
    /// borda oposta: as linhas da guia se repartem até ela, e `entre_linhas` deixa de valer nelas
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub segunda: Option<SegundaBorda>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub estacoes: Vec<Estacao>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grupos: Vec<Grupo>,
    /// conferir colisão e espaço da ferramenta
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acesso: Option<Acesso>,
    // ---- calculado
    #[serde(default)]
    pub pontos: Vec<PontoFileira>,
    /// lugar das posições puladas, para a pessoa poder clicar nelas e devolver
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vagas: Vec<(u16, u16, V3)>,
    #[serde(default)]
    pub pecas: Vec<Instancia>,
    #[serde(default)]
    pub avisos: Vec<Aviso>,
    #[serde(default)]
    pub grupo: Option<Id>,
    #[serde(default)]
    pub assinatura: String,
    /// painel aberto: mostra os prendedores e deixa os arquivos das peças como estão
    #[serde(skip)]
    pub em_edicao: bool,
}

impl Fileira {
    /// Fileira na face em `apoio` da peça `comp`, com valores de partida proporcionais ao diâmetro.
    pub fn nova(comp: Id, apoio: V3, viva_apoio: Viva, guia: Guia, fam: &Familia, t: &Tamanho) -> Self {
        let d = t.diametro_nominal().unwrap_or(4.);
        let r = |x: f64| num((x * 2.).ceil() / 2.);
        let mut f = Fileira {
            id: Id(0),
            nome: String::new(),
            comp,
            apoio,
            viva_apoio,
            guia,
            distancia: r(3. * d),
            outro_lado: false,
            divisao: Divisao::Passo { passo: r(5. * d), centrar: true },
            folga_ini: r(3. * d),
            folga_fim: r(3. * d),
            linhas: "1".into(),
            entre_linhas: r(4. * d),
            alternada: false,
            familia: fam.id.clone(),
            tamanho: t.designacao.clone(),
            comprimento: None,
            cabeca_oposta: false,
            superior: vec![],
            inferior: vec![],
            furar: true,
            folga: 1,
            furo: String::new(),
            vao: VAO_PADRAO,
            excecoes: vec![],
            min_borda: None,
            min_passo: PASSO_MINIMO,
            min_entre: ENTRE_LINHAS_MINIMO,
            leve: Leve::Auto,
            sem_furo: vec![],
            estagio: Estagio::Final,
            estagio_pecas: vec![],
            piloto: String::new(),
            guias_extras: vec![],
            segunda: None,
            estacoes: vec![],
            grupos: vec![],
            acesso: None,
            pontos: vec![],
            vagas: vec![],
            pecas: vec![],
            avisos: vec![],
            grupo: None,
            assinatura: String::new(),
            em_edicao: false,
        };
        f.itens_de_partida(fam);
        f
    }

    /// Parafuso nasce com arruela e porca; os outros prendedores não têm itens.
    fn itens_de_partida(&mut self, fam: &Familia) {
        if !fam.tipo.e_parafuso() {
            self.superior.clear();
            self.inferior.clear();
        } else if self.inferior.is_empty() {
            self.definir_pilha(true, true);
        }
    }

    /// Arruela e porca, com o mesmo sentido do assistente: a arruela vai nos dois lados.
    pub fn definir_pilha(&mut self, arruela: bool, porca: bool) {
        let op = OpcoesFixadores::default();
        let it = |f: &String| ItemPilha { familia: f.clone(), tamanho: None };
        self.superior = arruela.then(|| it(&op.familia_arruela)).into_iter().collect();
        self.inferior = self.superior.clone();
        self.inferior.extend(porca.then(|| it(&op.familia_porca)));
    }

    /// Tem arruela, tem porca.
    pub fn tem_na_pilha(&self) -> (bool, bool) {
        let op = OpcoesFixadores::default();
        let tem = |f: &str| self.superior.iter().chain(&self.inferior).any(|i| i.familia == f);
        (tem(&op.familia_arruela), tem(&op.familia_porca))
    }

    /// Troca a família mantendo o diâmetro mais perto do que está. As posições não mudam.
    pub fn trocar_familia(&mut self, lib: &Biblioteca, id: &str) {
        let Some(fam) = lib.familia(id) else { return };
        let d = lib.familia(&self.familia).and_then(|f| f.tamanho(&self.tamanho)).and_then(|t| t.diametro_nominal()).unwrap_or(0.);
        let Some(t) = tamanho_perto(fam, d) else { return };
        // de parafuso para parafuso a pilha escolhida fica, mesmo sem arruela e sem porca
        let era = lib.familia(&self.familia).is_some_and(|f| f.tipo.e_parafuso());
        self.familia = fam.id.clone();
        self.tamanho = t.designacao.clone();
        self.comprimento = None;
        self.furo.clear();
        if !(era && fam.tipo.e_parafuso()) {
            self.itens_de_partida(fam);
        }
    }

    pub fn excecao(&self, linha: u16, pos: u16) -> Option<&Acao> {
        self.excecoes.iter().find(|e| (e.linha, e.pos) == (linha, pos)).map(|e| &e.acao)
    }

    /// Põe, troca ou (`None`) tira a exceção de um prendedor.
    pub fn definir_excecao(&mut self, linha: u16, pos: u16, acao: Option<Acao>) {
        self.excecoes.retain(|e| (e.linha, e.pos) != (linha, pos));
        if let Some(acao) = acao {
            self.excecoes.push(Excecao { linha, pos, acao });
            self.excecoes.sort_by_key(|e| (e.linha, e.pos));
        }
    }

    /// Peças furadas, na ordem em que aparecem.
    pub fn atravessadas(&self) -> Vec<Id> {
        let mut v: Vec<Id> = vec![];
        for t in self.pontos.iter().flat_map(|p| &p.trechos) {
            if !v.contains(&t.comp) {
                v.push(t.comp);
            }
        }
        v
    }

    /// Eixos no mundo. `None`: a peça da face saiu.
    pub(crate) fn eixos(&self, a: &Assembly) -> Option<Vec<(V3, V3)>> {
        let pl = a.node(self.comp)?.placement;
        Some(self.pontos.iter().map(|p| (pl.point(p.p), unit(pl.dir(p.dir)))).collect())
    }

    /// Furos que a peça `comp` recebe, um comando por diâmetro, boca e profundidade iguais.
    pub(crate) fn furos_da_peca(&self, a: &Assembly, comp: Id) -> Vec<Hole> {
        let (Some(base), Some(alvo)) = (a.node(self.comp).map(|n| n.placement), a.node(comp).map(|n| n.placement)) else { return vec![] };
        if !self.furar || self.sem_furo.contains(&comp) {
            return vec![];
        }
        // arredondar tira o ruído das duas transformações: sem isso, mover o conjunto regravaria as peças
        let redondo = |v: V3, k: f64| v.map(|x| (x * k).round() / k + 0.);
        let mut v: Vec<Hole> = vec![];
        let piloto = self.estagio_da(comp) == Estagio::Piloto;
        for p in &self.pontos {
            for (i, t) in p.trechos.iter().enumerate().filter(|(_, t)| t.comp == comp) {
                let boca = [0, 1, 2].map(|k| p.p[k] + p.dir[k] * t.ini);
                let (q, d) = (redondo(alvo.to_local(base.point(boca)), 1e7), redondo(unit(alvo.dir_to_local(base.dir(p.dir))), 1e10));
                let kind = match p.cone {
                    Some([dk, ang]) if i == 0 && dk > p.furo && !piloto => HoleKind::Escareado { diameter: valor_cota(dk), angle: valor_cota(ang) },
                    _ => HoleKind::Simples,
                };
                // a peça volta a aparecer adiante (tubo, aba dobrada): o furo para antes da outra parede
                let depth = if t.livre > 0. { Extent::Blind(valor_cota(((t.fim - t.ini + (t.livre * 0.5).min(1.)) * 1e3).round() / 1e3)) } else { Extent::ThroughAll };
                let dia = valor_cota(if piloto { p.piloto } else { p.furo });
                match v.iter_mut().find(|h| h.kind == kind && h.depth == depth && h.diameter == dia) {
                    Some(h) => {
                        h.points.push(PointRef::Fixed(q));
                        h.extra.dirs.push(d);
                    }
                    None => v.push(Hole {
                        sketch: Id(0),
                        kind,
                        diameter: dia,
                        depth,
                        thread: None,
                        thread_modeled: false,
                        standard: None,
                        points: vec![PointRef::Fixed(q)],
                        dir: None,
                        reverse: false,
                        tip: None,
                        taper: "0".into(),
                        left_hand: false,
                        extra: fenkra_core::HoleExtra { dirs: vec![d], ..Default::default() },
                    }),
                }
            }
        }
        v
    }
}

/// Tamanho utilizável de diâmetro nominal mais perto de `d`.
pub fn tamanho_perto(fam: &Familia, d: f64) -> Option<&Tamanho> {
    fam.tamanhos.iter().filter(|t| t.bloqueado.is_none()).filter_map(|t| t.diametro_nominal().map(|x| (t, (x - d).abs()))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0)
}

/// A família serve numa fileira: rebite, pino com colar ou parafuso.
pub fn serve(fam: &Familia) -> bool {
    matches!(fam.tipo, TipoFixador::Rebite | TipoFixador::PinoComColar) || (fam.tipo.e_parafuso() && fam.tipo != TipoFixador::Prisioneiro)
}

/// Diâmetro e ângulo do cone da cabeça embutida; `None` na cabeça saliente.
fn cone(fam: &Familia, t: &Tamanho) -> Option<[f64; 2]> {
    let ang = match fam.gerador.as_str() {
        "rebite_escareado" => 2. * fenkra_solidos::rebites::MEIO_ANGULO_ESCAREADO,
        "parafuso_escareado" => 90.,
        _ => return None,
    };
    Some([t.valor("dk")?, ang])
}

/// Furo do prendedor na folga pedida: 0 no mínimo da faixa, 2 no máximo. `false`: a biblioteca não tem
/// faixa para ele, e vale o diâmetro do corpo.
fn furo_do(fam: &Familia, t: &Tamanho, folga: u8) -> Option<(f64, bool)> {
    if t.furo_min.is_none() {
        if let Some(m) = fenkra_solidos::hardware::metric(&t.designacao) {
            return Some((m.clearance[folga.min(2) as usize], true));
        }
    }
    match fam.faixa_furo(t) {
        Some((a, b)) => Some(((((a + b) / 2. + (b - a) / 2. * (folga.min(2) as f64 - 1.)) * 1e3).round() / 1e3, true)),
        None => t.diametro_nominal().map(|d| (d, false)),
    }
}

// ---------------------------------------------------------------- guia

/// Pedaço da guia entre dois pontos vizinhos, com as tangentes nas pontas e o comprimento de arco.
struct Pedaco {
    a: V3,
    b: V3,
    ta: V3,
    tb: V3,
    l: f64,
}

/// Curva lisa pelos pontos amostrados da guia, percorrida pelo comprimento de arco.
struct Curva {
    pedacos: Vec<Pedaco>,
    total: f64,
    fechada: bool,
}

fn soma(a: V3, d: V3, k: f64) -> V3 {
    [0, 1, 2].map(|i| a[i] + d[i] * k)
}

fn angulo(a: V3, b: V3) -> f64 {
    norm(cross(a, b)).atan2(dot(a, b))
}

/// Arco sobre arco/corda para uma corda que gira `t` radianos: exato no círculo.
fn arco_por_corda(t: f64) -> f64 {
    if t < 1e-6 { 1. } else { (t / 2.) / (t / 2.).sin() }
}

/// Espelha a tangente pela corda: num arco de círculo é a tangente da outra ponta.
fn espelhar(corda: V3, t: V3) -> V3 {
    let k = 2. * dot(corda, t);
    unit([0, 1, 2].map(|i| corda[i] * k - t[i]))
}

impl Curva {
    fn nova(mut p: Vec<V3>) -> Result<Curva, String> {
        p.dedup_by(|a, b| norm(sub(*a, *b)) < 1e-7);
        if p.len() < 2 {
            return Err("a guia não tem comprimento".into());
        }
        let n = p.len() - 1;
        let fechada = p.len() > 3 && norm(sub(p[0], p[n])) < TOL_JUNTA;
        let corda: Vec<(V3, f64)> = p.windows(2).map(|w| (unit(sub(w[1], w[0])), norm(sub(w[1], w[0])))).collect();
        // tangente num ponto do meio: a do círculo pelas duas cordas; quina (mais de 17°) não tem tangente
        let no_meio = |i: usize, j: usize| -> Option<V3> {
            let ((u, lu), (v, lv)) = (corda[i], corda[j]);
            (angulo(u, v) < 0.3).then(|| unit([0, 1, 2].map(|k| u[k] * lv + v[k] * lu)))
        };
        let mut pedacos = vec![];
        for i in 0..n {
            let antes = if i > 0 { no_meio(i - 1, i) } else if fechada { no_meio(n - 1, 0) } else { None };
            let depois = if i + 1 < n { no_meio(i, i + 1) } else if fechada { no_meio(n - 1, 0) } else { None };
            let (u, c) = corda[i];
            let (ta, tb) = match (antes, depois) {
                (Some(a), Some(b)) => (a, b),
                (Some(a), None) => (a, espelhar(u, a)),
                (None, Some(b)) => (espelhar(u, b), b),
                (None, None) => (u, u),
            };
            pedacos.push(Pedaco { a: p[i], b: p[i + 1], ta, tb, l: c * arco_por_corda(angulo(ta, tb)) });
        }
        let total = pedacos.iter().map(|x| x.l).sum();
        Ok(Curva { pedacos, total, fechada })
    }

    /// Ponto e tangente a `s` mm do começo (Hermite cúbica com velocidade constante nas pontas).
    fn em(&self, s: f64) -> (V3, V3) {
        let mut s = s.clamp(0., self.total);
        let mut k = 0;
        while k + 1 < self.pedacos.len() && s > self.pedacos[k].l {
            s -= self.pedacos[k].l;
            k += 1;
        }
        let q = &self.pedacos[k];
        let u = (s / q.l).clamp(0., 1.);
        let (u2, u3) = (u * u, u * u * u);
        let (h0, h1, h2, h3) = (2. * u3 - 3. * u2 + 1., u3 - 2. * u2 + u, -2. * u3 + 3. * u2, u3 - u2);
        let (g0, g1, g2, g3) = (6. * u2 - 6. * u, 3. * u2 - 4. * u + 1., -6. * u2 + 6. * u, 3. * u2 - 2. * u);
        (
            [0, 1, 2].map(|i| h0 * q.a[i] + h1 * q.l * q.ta[i] + h2 * q.b[i] + h3 * q.l * q.tb[i]),
            unit([0, 1, 2].map(|i| g0 * q.a[i] + g1 * q.l * q.ta[i] + g2 * q.b[i] + g3 * q.l * q.tb[i])),
        )
    }
}

/// Emenda as polilinhas pelas pontas, em qualquer ordem e sentido.
fn encadear(mut resto: Vec<Vec<V3>>) -> Result<Vec<V3>, String> {
    resto.retain(|p| p.len() >= 2);
    if resto.is_empty() {
        return Err("a guia não tem comprimento".into());
    }
    let mut c = resto.remove(0);
    let perto = |a: V3, b: V3| norm(sub(a, b)) < TOL_JUNTA;
    while !resto.is_empty() {
        let (ini, fim) = (c[0], c[c.len() - 1]);
        let Some(i) = resto.iter().position(|p| [p[0], p[p.len() - 1]].iter().any(|q| perto(*q, ini) || perto(*q, fim))) else {
            return Err("as arestas da guia não se tocam: escolha uma sequência só".into());
        };
        let mut p = resto.remove(i);
        if perto(p[0], fim) || perto(p[p.len() - 1], fim) {
            if !perto(p[0], fim) {
                p.reverse();
            }
            c.extend(p.into_iter().skip(1));
        } else {
            if !perto(p[p.len() - 1], ini) {
                p.reverse();
            }
            p.pop();
            p.extend(c);
            c = p;
        }
    }
    Ok(c)
}

/// Lugares ao longo da guia de comprimento `l`, contados do começo dela.
fn lugares(d: &Divisao, l: f64, fechada: bool, ini: f64, fim: f64, vars: &HashMap<String, f64>) -> Result<(Vec<f64>, f64), String> {
    let val = |e: &str, nome: &str| expr::eval_str(e, vars).map_err(|_| format!("{nome} inválido: {e}"));
    let util = l - ini - fim;
    if util < -1e-9 {
        return Err(format!("as folgas das pontas ({} mm) passam do comprimento da guia ({} mm)", num(ini + fim), num((l * 100.).round() / 100.)));
    }
    let util = util.max(0.);
    // laço completo sem folga: o último ponto cairia sobre o primeiro
    let laco = fechada && ini + fim < 1e-9;
    let (n, passo, desloca) = match d {
        Divisao::Passo { passo, centrar } => {
            let p = val(passo, "passo")?;
            if p <= 1e-6 {
                return Err("o passo precisa ser maior que zero".into());
            }
            if util / p > MAXIMO as f64 {
                return Err(format!("passo pequeno demais: passaria de {MAXIMO} prendedores numa linha"));
            }
            let vaos = (util / p + 1e-6).floor() as usize;
            if laco {
                (vaos.max(1), p, 0.)
            } else {
                (vaos + 1, p, if *centrar { (util - vaos as f64 * p) / 2. } else { 0. })
            }
        }
        Divisao::Quantidade { n } => {
            let q = val(n, "quantidade")?.round();
            if !(1. ..=MAXIMO as f64).contains(&q) {
                return Err(format!("a quantidade precisa ficar entre 1 e {MAXIMO}"));
            }
            let q = q as usize;
            match (laco, q) {
                (true, _) => (q, util / q as f64, 0.),
                (_, 1) => (1, util, util / 2.),
                _ => (q, util / (q - 1) as f64, 0.),
            }
        }
    };
    Ok(((0..n).map(|i| ini + desloca + passo * i as f64).collect(), passo))
}

// ---------------------------------------------------------------- face

/// Face de apoio com a normal para fora do material.
struct Face {
    forma: Shape,
    sinal: f64,
}

impl Face {
    fn perto(&self, p: V3) -> Result<(V3, V3), String> {
        let (q, n) = self.forma.surface_near(p).map_err(|e| e.0)?;
        Ok((q, unit(n.map(|x| x * self.sinal))))
    }
}

/// Anda `dist` mm sobre a face a partir de `q` (normal `n`), na direção tangente `m`. O caminho é o que
/// segue reto na superfície: a cada passo a direção gira junto com a normal, e o comprimento é o do arco.
/// `None`: saiu da face.
fn andar(f: &Face, q: V3, n: V3, m: V3, dist: f64) -> Result<Option<(V3, V3)>, String> {
    Ok(andar_com_direcao(f, q, n, m, dist)?.map(|x| (x.0, x.1)))
}

/// Passo em que a face já é plana para a conta (mm): o desvio da tangente é passo² / 2R.
const PASSO_PLANO: f64 = 1e-3;

/// Parte de `r` que não é da normal `n`.
fn tangente(r: V3, n: V3) -> f64 {
    norm(soma(r, n, -dot(r, n)))
}

/// Como [`andar`], com a direção em que se chega.
fn andar_com_direcao(f: &Face, mut q: V3, mut n: V3, mut m: V3, dist: f64) -> Result<Option<(V3, V3, V3)>, String> {
    let mut falta = dist;
    let mut h = dist;
    for _ in 0..400 {
        if falta < 1e-7 {
            return Ok(Some((q, n, m)));
        }
        let alvo = soma(q, m, h);
        let (mut q1, mut n1) = f.perto(alvo)?;
        let mut t = angulo(n, n1);
        if t > 0.25 && h > 1e-3 {
            h /= 2.;
            continue;
        }
        // projetado dentro da face, o desvio é só pela normal; se tem parte tangente, parou na borda
        let desvio = tangente(sub(alvo, q1), n1);
        if desvio > 1e-4 + 1e-3 * h * t {
            return Ok(None);
        }
        let mut arco = norm(sub(q1, q)) * arco_por_corda(t);
        // O kernel classifica o ponto pelos parâmetros da face, com 1e-7 rad no cilindro: a menos de 1e-7 × R de
        // uma aresta (5e-5 mm com R = 500) ele devolve a aresta, seja a borda, seja a costura. Encolher o passo não
        // sai dali. Num passo deste tamanho o alvo já está na face; só falta saber se ela continua até ele: sim
        // quando a aresta ficou adiante, e, quando ficou para trás, se um ponto mais à frente ainda cai na face
        if h <= PASSO_PLANO && desvio > 1e-9 {
            let segue = arco > h || {
                let a = soma(alvo, m, PASSO_PLANO);
                let (b, nb) = f.perto(a)?;
                tangente(sub(a, b), nb) < 0.5 * PASSO_PLANO
            };
            if segue {
                (q1, n1, t, arco) = (alvo, n, 0., h);
            }
        }
        if arco < 1e-12 {
            return Ok(None);
        }
        if arco > falta + 1e-9 {
            h *= falta / arco;
            continue;
        }
        falta -= arco;
        let eixo = cross(n, n1);
        if norm(eixo) > 1e-12 {
            m = rotvec(m, unit(eixo).map(|x| x * t));
        }
        m = unit(soma(m, n1, -dot(m, n1)));
        (q, n) = (q1, n1);
        h = falta;
    }
    Err("a distância sobre a face não convergiu".into())
}

// ---------------------------------------------------------------- cálculo

/// Peça que a fileira pode atravessar.
struct Material {
    comp: Id,
    nome: String,
    arquivo: PathBuf,
    forma: Shape,
    /// da peça da face para esta
    para_ela: Placement,
    caixa: (V3, V3),
}

impl Material {
    /// A reta passa pela caixa da peça? Evita perguntar ao kernel por peça longe.
    fn na_caixa(&self, p: V3, d: V3) -> bool {
        let (mut t0, mut t1) = (f64::MIN, f64::MAX);
        for k in 0..3 {
            let (lo, hi) = (self.caixa.0[k] - 0.1, self.caixa.1[k] + 0.1);
            if d[k].abs() < 1e-12 {
                if p[k] < lo || p[k] > hi {
                    return false;
                }
                continue;
            }
            let (a, b) = ((lo - p[k]) / d[k], (hi - p[k]) / d[k]);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
        t0 <= t1
    }
}

/// Tipo de prendedor já medido.
struct Tipo<'a> {
    fam: &'a Familia,
    t: &'a Tamanho,
    d: f64,
    furo: f64,
    piloto: f64,
    cone: Option<[f64; 2]>,
    sup: Vec<crate::fixadores::ItemMedido>,
    inf: Vec<crate::fixadores::ItemMedido>,
}

fn dist_segmento(q: V3, a: V3, b: V3) -> f64 {
    let e = sub(b, a);
    let t = (dot(sub(q, a), e) / dot(e, e).max(1e-18)).clamp(0., 1.);
    norm(sub(q, soma(a, e, t)))
}

/// Junta em um aviso só os prendedores com o mesmo problema, com o pior valor.
struct Pior {
    pontos: Vec<(u16, u16)>,
    valor: f64,
    limite: f64,
}

impl Pior {
    fn novo() -> Self {
        Pior { pontos: vec![], valor: f64::MAX, limite: 0. }
    }
    fn ver(&mut self, chave: (u16, u16), valor: f64, limite: f64) {
        if valor < limite - 1e-6 {
            if !self.pontos.contains(&chave) {
                self.pontos.push(chave);
            }
            if valor < self.valor {
                (self.valor, self.limite) = (valor, limite);
            }
        }
    }
    fn aviso(self, out: &mut Vec<Aviso>, texto: impl Fn(usize, String, String) -> String) {
        if !self.pontos.is_empty() {
            let mm = |x: f64| num((x * 100.).round() / 100.);
            out.push(Aviso { erro: false, texto: texto(self.pontos.len(), mm(self.valor), mm(self.limite)), pontos: self.pontos });
        }
    }
}

fn conta(n: usize) -> String {
    if n == 1 { "1 prendedor".to_string() } else { format!("{n} prendedores") }
}

/// Material que a reta do eixo cruza, em ordem.
fn no_eixo(mats: &[Material], q: V3, u: V3) -> Vec<Trecho> {
    let mut todos: Vec<Trecho> = vec![];
    for mt in mats {
        let (p, d) = (mt.para_ela.point(q), unit(mt.para_ela.dir(u)));
        if mt.na_caixa(p, d) {
            if let Ok(c) = mt.forma.ray_hits(p, d) {
                todos.extend(trechos_da_forma(mt.comp, &c));
            }
        }
    }
    todos.sort_by(|a, b| a.ini.total_cmp(&b.ini));
    todos
}

/// Uma guia pronta para receber linhas.
struct Faixa {
    curva: Curva,
    /// para que lado da guia as linhas vão
    lado: f64,
    /// da guia à primeira linha
    dist: f64,
    /// borda oposta e a distância dela à última linha
    ate: Option<(Curva, f64)>,
}

struct Resultado {
    pontos: Vec<PontoFileira>,
    vagas: Vec<(u16, u16, V3)>,
    avisos: Vec<Aviso>,
}

fn curva_da_guia(guia: &mut Guia, lp: &LoadedPart, base: &Shape) -> Result<Curva, String> {
    let polis = match guia {
        Guia::Arestas(v) => {
            if v.is_empty() {
                return Err("escolha a guia: uma aresta da face ou uma curva da peça".into());
            }
            let mut polis = vec![];
            for (p, viva) in v.iter_mut() {
                let (q, nova) = releitura::reencontrar_aresta(lp, viva).ok_or("a aresta da guia sumiu da peça: escolha outra")?;
                (*p, *viva) = (q, nova);
                polis.push(base.edge_at(q).map_err(|e| e.0)?);
            }
            polis
        }
        Guia::Curva { feature } => {
            if let Some(c) = lp.result.curves.iter().find(|c| c.id == *feature) {
                vec![c.pts.clone()]
            } else if let Some(s) = lp.result.sketches.iter().find(|s| s.feature == *feature) {
                let v = |p: &[f32; 3]| p.map(|x| x as f64);
                s.lines.chunks_exact(2).map(|w| vec![v(&w[0]), v(&w[1])]).collect()
            } else {
                return Err("a curva da guia sumiu da peça: escolha outra".into());
            }
        }
    };
    Curva::nova(encadear(polis)?)
}

/// Para que lado da guia fica a fileira: na aresta, para dentro da face.
fn lado_da_guia(face: &Face, guia: &Guia, curva: &Curva, outro_lado: bool) -> Result<f64, String> {
    let escolhido = if outro_lado { -1. } else { 1. };
    if matches!(guia, Guia::Curva { .. }) {
        return Ok(escolhido);
    }
    let (g, t) = curva.em(curva.total / 2.);
    let (q0, n0) = face.perto(g)?;
    if norm(sub(q0, g)) > 0.05 {
        return Err("a aresta escolhida não é da face de apoio".into());
    }
    let m = unit(cross(n0, t));
    let prova = (curva.total / 100.).clamp(0.01, 0.5);
    let dentro = [1., -1.].map(|s| andar(face, q0, n0, m.map(|x| x * s), prova).ok().flatten().is_some());
    match dentro {
        [true, false] => Ok(1.),
        [false, true] => Ok(-1.),
        [true, true] => Ok(escolhido),
        _ => Err("a face de apoio é estreita demais junto da guia".into()),
    }
}

/// Peças que a fileira pode atravessar, com a chave da forma de cada uma. As que ela já atravessa contam
/// mesmo escondidas ou só para visualização: esconder uma peça para olhar não pode tirar os furos dela.
fn materiais(a: &Assembly, fl: &Fileira, dir: Option<&Path>, cache: &mut PartCache) -> Vec<(Material, u64)> {
    let Some(base) = a.node(fl.comp).map(|n| n.placement) else { return vec![] };
    let mut ja = fl.atravessadas();
    ja.push(fl.comp);
    let meus: std::collections::HashSet<Id> = a.fileiras.iter().flat_map(|f| f.pecas.iter().map(|p| p.id)).chain(a.pilhas.iter().flat_map(|q| q.pecas.iter().copied())).collect();
    let mut v = vec![];
    for n in a.nodes.iter().filter(|n| !meus.contains(&n.id) && matches!(n.kind, NodeKind::Part { .. })) {
        let NodeKind::Part { path } = &n.kind else { continue };
        if !ja.contains(&n.id) && (n.mode != LoadMode::Editavel || !crate::view::shown(a, n.id)) {
            continue;
        }
        let full = full_path(dir, path);
        if cache.get(&full, true).is_ok_and(|p| p.doc.props.part_type == PartType::Hardware) {
            continue;
        }
        let Some((h, forma)) = cache.forma_sem_furos(&full) else { continue };
        // a caixa só é medida se a fileira for refeita: esta lista sai a cada solução
        v.push((Material { comp: n.id, nome: n.name.clone(), arquivo: full, forma, para_ela: n.placement.inverse().then(&base), caixa: ([0.; 3], [0.; 3]) }, h));
    }
    v
}

fn calcular(fl: &mut Fileira, mats: &[Material], vars: &HashMap<String, f64>, lp: &LoadedPart, lib: &Biblioteca) -> Result<Resultado, String> {
    let base = mats.iter().find(|m| m.comp == fl.comp).ok_or("a peça da face não tem corpo visível")?;
    let val = |e: &str, nome: &str| expr::eval_str(e, vars).map_err(|_| format!("{nome} inválida: {e}"));
    let mut avisos: Vec<Aviso> = vec![];

    // face de apoio
    let (pick, viva) = releitura::reencontrar_face(lp, &fl.viva_apoio, fl.apoio).ok_or("a face de apoio sumiu da peça: escolha outra")?;
    (fl.apoio, fl.viva_apoio) = (pick, viva);
    let forma = base.forma.face_copy(pick).map_err(|e| e.0)?;
    let (q, n) = base.forma.surface_near(pick).map_err(|e| e.0)?;
    // o clique cai na malha; guardado, o ponto é o da superfície
    fl.apoio = q;
    let (_, nf) = forma.surface_near(q).map_err(|e| e.0)?;
    let face = Face { forma, sinal: if dot(n, nf) < 0. { -1. } else { 1. } };

    // guias
    if val(&fl.distancia, "distância")? < 0. {
        return Err("a distância da guia não pode ser negativa: use o outro lado".into());
    }
    let (ini, fim) = (val(&fl.folga_ini, "folga")?.max(0.), val(&fl.folga_fim, "folga")?.max(0.));
    let linhas = val(&fl.linhas, "quantidade de linhas")?.round();
    if !(1. ..=LINHAS_POR_GUIA as f64).contains(&linhas) {
        return Err("as linhas precisam ficar entre 1 e 50".into());
    }
    let linhas = linhas as usize;
    // entre duas bordas o vão sai da largura; a medida só faz falta nas outras guias
    let usa_entre = linhas > 1 && (fl.segunda.is_none() || !fl.guias_extras.is_empty());
    let entre = if usa_entre { val(&fl.entre_linhas, "distância entre linhas")? } else { 0. };
    if usa_entre && entre <= 0. {
        return Err("a distância entre linhas precisa ser maior que zero".into());
    }
    let mut faixas: Vec<Faixa> = vec![];
    {
        let curva = curva_da_guia(&mut fl.guia, lp, &base.forma)?;
        let ate = match &mut fl.segunda {
            Some(b) => {
                let d = val(&b.distancia, "distância")?;
                if d < 0. {
                    return Err("a distância da borda oposta não pode ser negativa".into());
                }
                Some((curva_da_guia(&mut b.guia, lp, &base.forma)?, d))
            }
            None => None,
        };
        let lado = lado_da_guia(&face, &fl.guia, &curva, fl.outro_lado)?;
        faixas.push(Faixa { curva, lado, dist: val(&fl.distancia, "distância")?, ate });
    }
    for (i, g) in fl.guias_extras.iter_mut().enumerate() {
        let cada = |e: String| format!("guia {}: {e}", i + 2);
        let dist = val(&g.distancia, "distância").map_err(cada)?;
        if dist < 0. {
            return Err(cada("a distância da guia não pode ser negativa: use o outro lado".into()));
        }
        let curva = curva_da_guia(&mut g.guia, lp, &base.forma).map_err(cada)?;
        let lado = lado_da_guia(&face, &g.guia, &curva, g.outro_lado).map_err(cada)?;
        faixas.push(Faixa { curva, lado, dist, ate: None });
    }
    if faixas.len() > u16::MAX as usize / LINHAS_POR_GUIA as usize {
        return Err("são guias demais numa fileira só".into());
    }
    let fl: &Fileira = fl;

    // tipos de prendedor: o da fileira e os trocados
    let furo_mao = if fl.furo.trim().is_empty() { None } else { Some(val(&fl.furo, "diâmetro do furo")?) };
    let mut tipos: HashMap<(String, String), Tipo> = HashMap::new();
    let principal = (fl.familia.clone(), fl.tamanho.clone());
    let pedidos: Vec<(String, String)> = std::iter::once(principal.clone()).chain(
            fl.excecoes
                .iter()
                .map(|e| &e.acao)
                .chain(fl.grupos.iter().filter_map(|g| if let AcaoGrupo::Faz(a) = &g.acao { Some(a) } else { None }))
                .filter_map(|a| if let Acao::Trocar { familia, tamanho } = a { Some((familia.clone(), tamanho.clone())) } else { None }),
        )
        .collect();
    let piloto_mao = if fl.piloto.trim().is_empty() { None } else { Some(val(&fl.piloto, "diâmetro do piloto")?) };
    for ch in pedidos {
        if tipos.contains_key(&ch) {
            continue;
        }
        let fam = lib.familia(&ch.0).ok_or_else(|| format!("família desconhecida: {}", ch.0))?;
        if !serve(fam) {
            return Err(format!("{} não serve numa fileira: escolha rebite, pino com colar ou parafuso", fam.norma));
        }
        let t = fam.tamanho(&ch.1).ok_or_else(|| format!("{} não tem o tamanho {}", fam.norma, ch.1))?;
        let d = t.diametro_nominal().ok_or_else(|| format!("{} {} sem diâmetro nominal", fam.norma, ch.1))?;
        let (mut furo, da_faixa) = furo_do(fam, t, fl.folga).unwrap_or((d, false));
        if let (Some(f), true) = (furo_mao, ch == principal) {
            if f <= 0. {
                return Err("o diâmetro do furo precisa ser maior que zero".into());
            }
            if f < d - 1e-9 {
                avisos.push(Aviso { erro: false, texto: format!("Furo de {} mm menor que o corpo de {} mm: só com interferência", num(f), num(d)), pontos: vec![] });
            }
            furo = f;
        } else if !da_faixa && fl.furar {
            avisos.push(Aviso { erro: false, texto: format!("{} sem faixa de furo na biblioteca: usa o diâmetro do corpo, {} mm. Confira o ajuste", fam.norma, num(d)), pontos: vec![] });
        }
        let (mut sup, mut inf) = (vec![], vec![]);
        if fam.tipo.e_parafuso() {
            let op = OpcoesFixadores { superior: Some(fl.superior.clone()), inferior: Some(fl.inferior.clone()), ..Default::default() };
            let mut av = vec![];
            (sup, inf) = pilhas_pedidas(lib, &op, &t.designacao, false, &fl.nome, &mut av);
            avisos.extend(av.into_iter().map(|texto| Aviso { erro: false, texto, pontos: vec![] }));
        }
        // o piloto digitado vale para todos; num prendedor menor, em que ele não cabe, volta o sugerido
        let piloto = if !fl.tem_piloto() {
            0.
        } else {
            let sugerido = (d * PILOTO_SUGERIDO * 10.).round() / 10.;
            match piloto_mao {
                Some(p) if p > 0. && p < furo - 1e-9 => p,
                Some(_) if ch == principal => return Err(format!("o furo piloto precisa ser maior que zero e menor que o furo final, de {} mm", num(furo))),
                _ => sugerido,
            }
        };
        tipos.insert(ch, Tipo { fam, t, d, furo, piloto, cone: cone(fam, t), sup, inf });
    }

    // cada linha, cada lugar
    let mut pontos: Vec<PontoFileira> = vec![];
    let mut vagas = vec![];
    let mut fora: Vec<(u16, u16)> = vec![];
    let mut sem_material: Vec<(u16, u16)> = vec![];
    let mut curtos: Vec<(u16, u16)> = vec![];
    let mut falta_comprimento = 0f64;
    let mut longos: Vec<(u16, u16)> = vec![];
    let mut basta = 0f64;
    let mut estreitos: Vec<(u16, u16)> = vec![];
    let mut borda: Vec<(Id, Pior)> = vec![];
    let mut chapa = Pior::novo();
    let mut bordas: HashMap<(PathBuf, usize), Vec<Vec<V3>>> = HashMap::new();
    let ferramenta = match &fl.acesso {
        Some(x) => {
            let (d, h) = (val(&x.diametro, "diâmetro da ferramenta")?, val(&x.altura, "altura da ferramenta")?);
            if (x.cabeca || x.ponta) && (d <= 0. || h <= 0.) {
                return Err("o diâmetro e a altura da ferramenta precisam ser maiores que zero".into());
            }
            Some(confere::Ferramenta { d, h, cabeca: x.cabeca, ponta: x.ponta })
        }
        None => None,
    };
    let mut conferidos: Vec<confere::Conferido> = vec![];
    let mut fora_da_guia: std::collections::BTreeSet<String> = Default::default();
    for (faixa, linha) in (0..faixas.len()).flat_map(|g| (0..linhas).map(move |l| (g, l))) {
        let chave_linha = (faixa * LINHAS_POR_GUIA as usize + linha) as u16;
        let faixa = &faixas[faixa];
        let curva = &faixa.curva;
        // ponto da linha no lugar `s` da guia. `Err(true)`: entre as bordas não cabe
        let no_lugar = |s: f64| -> Result<Result<(V3, V3), bool>, String> {
            let (g, t) = curva.em(if curva.fechada { s.rem_euclid(curva.total) } else { s });
            let (q0, n0) = face.perto(g)?;
            let m = unit(cross(n0, t)).map(|x| x * faixa.lado);
            let d = match &faixa.ate {
                None => faixa.dist + entre * linha as f64,
                Some((oposta, sobra)) => {
                    let Some(l) = estacoes::ate_a_borda(&face, q0, n0, m, oposta)? else { return Ok(Err(false)) };
                    let util = l - faixa.dist - sobra;
                    if util < -1e-6 {
                        return Ok(Err(true));
                    }
                    // uma linha só vai no meio das duas
                    faixa.dist + util.max(0.) * if linhas == 1 { 0.5 } else { linha as f64 / (linhas - 1) as f64 }
                }
            };
            Ok(andar(&face, q0, n0, m, d)?.ok_or(false))
        };
        let (ss, passo) = lugares(&fl.divisao, curva.total, curva.fechada, ini, fim, vars)?;
        let laco = curva.fechada && ini + fim < 1e-9;
        let obrigatorios = obrigatorios(fl, mats, curva, laco, ini, fim, vars, &no_lugar, &mut fora_da_guia)?;
        let posicoes = if obrigatorios.is_empty() {
            estacoes::corridos(&ss, passo, curva.fechada)
        } else {
            let proprio = |t: u16| fl.passo_do_trecho(t).map(|e| val(e, "passo do trecho")).transpose();
            estacoes::com_estacoes(curva.total, laco, ini, fim, passo, &obrigatorios, &proprio)?
        };
        let posicoes: Vec<Lugar> = if fl.alternada && linha % 2 == 1 { posicoes.meios } else { posicoes.pontos };
        if posicoes.len() * linhas * faixas.len() > MAXIMO {
            return Err(format!("a fileira passaria de {MAXIMO} prendedores"));
        }
        for (i, lugar) in posicoes.iter().enumerate() {
            let ch = (chave_linha, i as u16);
            let excecao = fl.acao_de(ch.0, ch.1, lugar);
            let achou = no_lugar(lugar.s)?;
            if excecao == Some(&Acao::Pular) {
                vagas.extend(achou.ok().map(|(q, _)| (ch.0, ch.1, q)));
                continue;
            }
            let (q, n) = match achou {
                Ok(x) => x,
                Err(estreito) => {
                    let onde = if estreito { &mut estreitos } else { &mut fora };
                    onde.push(ch);
                    continue;
                }
            };
            let u = n.map(|x| -x);
            let tipo = match excecao {
                Some(Acao::Trocar { familia, tamanho }) => &tipos[&(familia.clone(), tamanho.clone())],
                _ => &tipos[&principal],
            };

            // material no eixo
            let todos = no_eixo(mats, q, u);
            let Some((b0, b1)) = bloco_da_pega(&todos, fl.vao).filter(|b| b.0.ini.abs() < 0.05) else {
                sem_material.push(ch);
                continue;
            };
            let (z0, z1) = (b0.ini, b1.fim);
            let mut trechos: Vec<TrechoPonto> = todos
                .iter()
                .filter(|t| t.ini >= z0 - 1e-9 && t.fim <= z1 + 1e-9)
                .map(|t| {
                    let (ini, fim) = if fl.cabeca_oposta { (z1 - t.fim, z1 - t.ini) } else { (t.ini - z0, t.fim - z0) };
                    // só interessa o que vem depois, no sentido da broca
                    let outro = todos.iter().filter(|o| o.comp == t.comp).map(|o| if fl.cabeca_oposta { t.ini - o.fim } else { o.ini - t.fim }).filter(|v| *v > -1e-9).fold(f64::MAX, f64::min);
                    TrechoPonto { comp: t.comp, ini: ini + 0., fim, livre: if outro == f64::MAX { 0. } else { outro.max(1e-6) } }
                })
                .collect();
            trechos.sort_by(|a, b| a.ini.total_cmp(&b.ini));
            let (p, dir) = if fl.cabeca_oposta { (soma(q, u, z1), n) } else { (soma(q, u, z0), u) };
            let pega = z1 - z0;

            // comprimento
            let serie = tipo.fam.comprimentos_de(tipo.t);
            let maior = serie.last().copied().unwrap_or(0.);
            let (w1, w2): (f64, f64) = (tipo.sup.iter().map(|i| i.altura).sum(), tipo.inf.iter().map(|i| i.altura).sum());
            let (precisa, automatico) = match tipo.fam.tipo {
                TipoFixador::Rebite => (pega + SOBRA_REBITE * tipo.d, rebite_pela_pega(tipo.fam, tipo.t, pega)),
                TipoFixador::PinoComColar => (pega + tipo.t.valor("sobra").unwrap_or(0.), pino_colar_pela_pega(tipo.fam, tipo.t, pega)),
                _ => {
                    let sobra = if tipo.inf.is_empty() { 0. } else { crate::fixadores::ROSCA_ALEM_PORCA_PADRAO * tipo.t.valor("P").unwrap_or(0.) };
                    let x = pega + w1 + w2 + sobra;
                    (x, comprimento_da_serie(&serie, x, "", "", "", &mut vec![]).filter(|l| *l >= x - 1e-9))
                }
            };
            let fixo = fl.comprimento.filter(|_| !matches!(excecao, Some(Acao::Trocar { .. })));
            let comprimento = fixo.or(automatico).unwrap_or(maior);
            if comprimento < precisa - 1e-6 {
                curtos.push(ch);
                falta_comprimento = falta_comprimento.max(precisa);
            } else if let (Some(f), Some(a)) = (fixo, automatico) {
                // preso à mão e maior que o necessário: a pega dele não é a desta espessura
                if f > a + 1e-6 {
                    longos.push(ch);
                    basta = basta.max(a);
                }
            }

            // borda: o centro na entrada e na saída de cada peça atravessada; vale a pior, com o nome da peça
            let min_borda = fl.min_borda.unwrap_or(BORDA_MINIMA[tipo.cone.is_some() as usize]) * tipo.d;
            for t in &trechos {
                let Some(mt) = mats.iter().find(|m| m.comp == t.comp) else { continue };
                for z in [t.ini, t.fim] {
                    let e = mt.para_ela.point(soma(p, dir, z));
                    let Ok(Some(f)) = mt.forma.face_index(e, 0.05) else { continue };
                    let contorno = bordas.entry((mt.arquivo.clone(), f)).or_insert_with(|| mt.forma.face_copy(e).and_then(|c| c.free_edges()).unwrap_or_default());
                    let d = contorno.iter().flat_map(|l| l.windows(2)).map(|w| dist_segmento(e, w[0], w[1])).fold(f64::MAX, f64::min);
                    let k = borda.iter().position(|x| x.0 == t.comp).unwrap_or_else(|| {
                        borda.push((t.comp, Pior::novo()));
                        borda.len() - 1
                    });
                    borda[k].1.ver(ch, d, min_borda);
                }
            }
            // o cone precisa caber na chapa da cabeça
            if let (Some([dk, ang]), Some(t)) = (tipo.cone, trechos.first()) {
                let k = (dk - tipo.furo) / 2. / (ang / 2.).to_radians().tan();
                chapa.ver(ch, t.fim - t.ini, k);
            }
            if ferramenta.is_some() {
                let medida = |c: &str| tipo.t.valor(c);
                let d_cabeca = medida("dk").or_else(|| medida("s").map(|s| s / 30f64.to_radians().cos())).unwrap_or(tipo.d);
                let maior_item = |v: &[crate::fixadores::ItemMedido]| v.iter().filter_map(|i| i.diametro).fold(0., f64::max);
                let resto = comprimento - pega - w1;
                let sobras = confere::Sobras {
                    // a cabeça embutida não passa da face
                    cabeca: tipo.cone.is_none().then(|| (d_cabeca.max(maior_item(&tipo.sup)) / 2., w1 + medida("k").unwrap_or(0.))),
                    ponta: Some((tipo.d.max(maior_item(&tipo.inf)).max(medida("Dc").unwrap_or(0.)) / 2., resto)),
                };
                let [sobe, desce] = confere::curvatura(&face, q, n);
                conferidos.push(confere::Conferido { ch, p, dir, pega, curva: if fl.cabeca_oposta { [desce, sobe] } else { [sobe, desce] }, sobras });
            }
            pontos.push(PontoFileira { linha: ch.0, pos: ch.1, p, dir, trechos, familia: tipo.fam.id.clone(), tamanho: tipo.t.designacao.clone(), comprimento, corpo: tipo.d, furo: tipo.furo, piloto: tipo.piloto, trecho: lugar.trecho, estacao: lugar.estacao, cone: tipo.cone });
        }
    }

    // vizinhos: na mesma linha vale o passo mínimo; entre linhas, o outro
    let (mut perto, mut cruzado) = (Pior::novo(), Pior::novo());
    for (i, a) in pontos.iter().enumerate() {
        for b in &pontos[i + 1..] {
            let (alvo, k) = if a.linha == b.linha { (&mut perto, fl.min_passo) } else { (&mut cruzado, fl.min_entre) };
            let lim = k * a.corpo.max(b.corpo);
            let v = sub(a.p, b.p);
            if v.iter().any(|x| x.abs() > lim) {
                continue;
            }
            let d = norm(v);
            alvo.ver((a.linha, a.pos), d, lim);
            alvo.ver((b.linha, b.pos), d, lim);
        }
    }

    let mut lista = |erro: bool, pontos: Vec<(u16, u16)>, texto: String| {
        if !pontos.is_empty() {
            avisos.push(Aviso { erro, texto: format!("{} {texto}", conta(pontos.len())), pontos });
        }
    };
    lista(false, fora, "sem lugar na face".into());
    lista(false, estreitos, "sem largura entre as duas bordas".into());
    lista(false, sem_material, "sem material no eixo".into());
    let falta = num((falta_comprimento * 10.).round() / 10.);
    lista(true, curtos, format!("com comprimento curto: a pilha pede L ≥ {falta} mm"));
    lista(false, longos, format!("com comprimento longo: para esta espessura basta L {}", num(basta)));
    for (c, x) in borda {
        let nome = mats.iter().find(|m| m.comp == c).map_or("", |m| m.nome.as_str());
        x.aviso(&mut avisos, |n, v, l| format!("{nome}: {} a {v} mm da borda; a regra prática pede {l} mm", conta(n)));
    }
    perto.aviso(&mut avisos, |n, v, l| format!("{} com passo de {v} mm; a regra prática pede {l} mm", conta(n)));
    cruzado.aviso(&mut avisos, |n, v, l| format!("{} a {v} mm da linha vizinha; a regra prática pede {l} mm", conta(n)));
    chapa.aviso(&mut avisos, |n, v, l| format!("{}: o cone de {l} mm atravessa a chapa da cabeça, de {v} mm", conta(n)));
    avisos.extend(fora_da_guia.into_iter().map(|texto| Aviso { erro: false, texto, pontos: vec![] }));
    if let Some(f) = &ferramenta {
        confere::conferir(&conferidos, mats, f, &mut avisos);
    }
    Ok(Resultado { pontos, vagas, avisos })
}

/// Lugares das estações numa linha: (lugar, índice da estação, largura dela). O que não serve sai em
/// `avisos`, uma vez só por texto.
#[allow(clippy::too_many_arguments)]
fn obrigatorios(
    fl: &Fileira,
    mats: &[Material],
    curva: &Curva,
    laco: bool,
    ini: f64,
    fim: f64,
    vars: &HashMap<String, f64>,
    no_lugar: &dyn Fn(f64) -> Result<Result<(V3, V3), bool>, String>,
    avisos: &mut std::collections::BTreeSet<String>,
) -> Result<Vec<(f64, u16, f64)>, String> {
    let val = |e: &str, nome: &str| expr::eval_str(e, vars).map_err(|_| format!("{nome} inválida: {e}"));
    let exato = |s: f64| -> Result<Option<(V3, V3)>, String> { Ok(no_lugar(s)?.ok().map(|(q, n)| (q, n.map(|x| -x)))) };
    let mut amostras: Option<Vec<(f64, V3, V3)>> = None;
    let mut v = vec![];
    for (i, e) in fl.estacoes.iter().enumerate() {
        let afasta = val(&e.afastamento, "distância da estação")?.max(0.);
        let (centros, nome) = match &e.alvo {
            AlvoEstacao::Medida(m) => (vec![val(m, "posição da estação")?], format!("estação {}", i + 1)),
            AlvoEstacao::Peca(c) => {
                let Some(mt) = mats.iter().find(|m| m.comp == *c) else {
                    avisos.insert(format!("Estação {}: a peça está escondida ou sem corpo", i + 1));
                    continue;
                };
                if amostras.is_none() {
                    let l = curva.total;
                    let n = (l / (l / 400.).clamp(1., 5.)).ceil().max(2.) as usize;
                    let mut a = vec![];
                    for k in 0..=n {
                        let s = l * k as f64 / n as f64;
                        a.extend(exato(s)?.map(|(q, u)| (s, q, u)));
                    }
                    amostras = Some(a);
                }
                let mut toques = estacoes::contatos(mt, mats, fl.vao, amostras.as_deref().unwrap_or_default(), &exato)?;
                // na guia fechada, o contato que passa pela emenda vem partido em dois
                if let (true, [a, .., b]) = (curva.fechada, toques.as_slice()) {
                    if a.0 < 1e-6 && b.1 > curva.total - 1e-6 {
                        let junto = (b.0 - curva.total, a.1);
                        toques.pop();
                        toques[0] = junto;
                    }
                }
                if toques.is_empty() {
                    avisos.insert(format!("{}: a peça da estação não encosta na chapa ao longo da fileira", mt.nome));
                    continue;
                }
                if toques.iter().map(|t| t.1 - t.0).sum::<f64>() > curva.total / 2. {
                    avisos.insert(format!("{}: a peça acompanha a fileira e não serve de estação", mt.nome));
                    continue;
                }
                (toques.iter().map(|t| (t.0 + t.1) / 2.).collect(), mt.nome.clone())
            }
        };
        let mut meus: Vec<f64> = centros.iter().flat_map(|c| if afasta < 1e-9 { vec![*c] } else { vec![c - afasta, c + afasta] }).collect();
        let largura = meus.iter().copied().fold(f64::MIN, f64::max) - meus.iter().copied().fold(f64::MAX, f64::min);
        if laco {
            meus.iter_mut().for_each(|s| *s = s.rem_euclid(curva.total));
        }
        let antes = meus.len();
        meus.retain(|s| laco || (*s >= ini - 1e-6 && *s <= curva.total - fim + 1e-6));
        if meus.len() < antes {
            avisos.insert(format!("{nome}: fora do trecho entre as folgas das pontas"));
        }
        v.extend(meus.into_iter().map(|s| (s, i as u16, largura)));
    }
    Ok(v)
}

/// O que uma passada fez.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Relatorio {
    /// fileiras refeitas
    pub refeitas: Vec<Id>,
    pub erros: Vec<String>,
}

/// Refaz as fileiras que mudaram: a regra, a peça da face, uma peça atravessada ou a posição delas.
pub fn sincronizar(a: &mut Assembly, cache: &mut PartCache, dir: Option<&Path>, lib: &Biblioteca) -> Relatorio {
    let mut rel = Relatorio::default();
    for id in a.fileiras.iter().map(|f| f.id).collect::<Vec<_>>() {
        match refazer(a, id, cache, dir, lib) {
            Ok(true) => rel.refeitas.push(id),
            Ok(false) => {}
            Err(e) => {
                let Some(f) = a.fileiras.iter_mut().find(|f| f.id == id) else { continue };
                rel.erros.push(format!("{}: {e}", f.nome));
                // o que estava posto fica: a fileira só perde o direito de se dizer em dia
                f.avisos = vec![Aviso { erro: true, texto: e, pontos: vec![] }];
                f.assinatura.clear();
            }
        }
    }
    a.update_fileiras();
    rel
}

fn refazer(a: &mut Assembly, id: Id, cache: &mut PartCache, dir: Option<&Path>, lib: &Biblioteca) -> Result<bool, String> {
    let Some(mut fl) = a.fileira(id).cloned() else { return Ok(false) };
    let pasta = dir.ok_or("salve a montagem: os prendedores são arquivos na pasta dela")?;
    let Some(NodeKind::Part { path }) = a.node(fl.comp).map(|n| n.kind.clone()) else { return Err("a peça da face saiu da montagem".into()) };
    let (mut mats, chaves): (Vec<Material>, Vec<u64>) = materiais(a, &fl, dir, cache).into_iter().unzip();
    let vars = a.vars();

    // a regra (sem o que é calculado), as peças e onde elas estão
    let mut h = 0xcbf29ce484222325u64;
    for (m, k) in mats.iter().zip(&chaves) {
        let pl = m.para_ela;
        let v: Vec<i64> = pl.origin.iter().chain(pl.rot.iter().flatten()).map(|x| (x * 1e7).round() as i64).collect();
        crate::formas_disco::fnv(&mut h, format!("{}:{k}:{v:?}", m.comp.0).as_bytes());
    }
    let mut nomes: Vec<(&String, &f64)> = vars.iter().collect();
    nomes.sort_by(|x, y| x.0.cmp(y.0));
    crate::formas_disco::fnv(&mut h, format!("{nomes:?}").as_bytes());
    let assinar = |f: &Fileira| {
        let regra = Fileira { pontos: vec![], vagas: vec![], pecas: vec![], avisos: vec![], grupo: None, assinatura: String::new(), em_edicao: false, ..f.clone() };
        let mut h = h;
        crate::formas_disco::fnv(&mut h, serde_json::to_string(&regra).unwrap_or_default().as_bytes());
        format!("{h:016x}")
    };
    let assinatura = assinar(&fl);
    let vivos: std::collections::HashSet<Id> = a.nodes.iter().map(|n| n.id).collect();
    if fl.assinatura == assinatura && fl.pecas.iter().all(|p| vivos.contains(&p.id)) {
        // fechar o painel sem mudar nada ainda precisa acertar os furos
        acertar_recurso(a, id);
        return Ok(false);
    }

    mats.retain_mut(|m| m.forma.bbox().map(|b| m.caixa = b).is_some());
    let lp = cache.get(&full_path(dir, &path), true)?;
    let r = calcular(&mut fl, &mats, &vars, lp, lib)?;
    (fl.pontos, fl.vagas, fl.avisos) = (r.pontos, r.vagas, r.avisos);

    // componentes: o que cada chave pede
    struct Quer {
        chave: (u16, u16, u8),
        kind: NodeKind,
        local: Placement,
    }
    let (mut memo, mut velhos) = (HashMap::new(), vec![]);
    let mut quer: Vec<Quer> = vec![];
    for p in &fl.pontos {
        let (fam, t) = lib.familia(&p.familia).and_then(|f| f.tamanho(&p.tamanho).map(|t| (f, t))).ok_or("família desconhecida")?;
        let (mut sup, mut inf) = (vec![], vec![]);
        if fam.tipo.e_parafuso() {
            let op = OpcoesFixadores { superior: Some(fl.superior.clone()), inferior: Some(fl.inferior.clone()), ..Default::default() };
            (sup, inf) = pilhas_pedidas(lib, &op, &t.designacao, false, &fl.nome, &mut vec![]);
        }
        let fora = p.dir.map(|x| -x);
        let mut poe = |item: usize, fam: &Familia, t: &Tamanho, l: Option<f64>, origem: V3, z: V3| -> Result<(), String> {
            let (rel, _) = arquivo_fixador(pasta, fam, t, l, &mut memo, &mut velhos)?;
            quer.push(Quer { chave: (p.linha, p.pos, item as u8), kind: NodeKind::Part { path: rel }, local: orientado(origem, z) });
            Ok(())
        };
        let w1: f64 = sup.iter().map(|i| i.altura).sum();
        poe(0, fam, t, Some(p.comprimento), soma(p.p, fora, w1), fora)?;
        let mut item = 1;
        let mut subiu = 0.;
        for it in sup.iter().rev() {
            if let Some((f, t)) = lib.familia(&it.familia).and_then(|f| f.tamanho(&it.tamanho).map(|t| (f, t))) {
                poe(item, f, t, None, soma(p.p, fora, subiu), p.dir)?;
                item += 1;
                subiu += it.altura;
            }
        }
        let mut desceu = p.pega();
        for it in &inf {
            if let Some((f, t)) = lib.familia(&it.familia).and_then(|f| f.tamanho(&it.tamanho).map(|t| (f, t))) {
                poe(item, f, t, None, soma(p.p, p.dir, desceu), fora)?;
                item += 1;
                desceu += it.altura;
            }
        }
    }
    fl.avisos.extend(velhos.into_iter().map(|texto| Aviso { erro: false, texto, pontos: vec![] }));

    // grupo da fileira na árvore, dentro do grupo dos fixadores
    if !fl.grupo.is_some_and(|g| vivos.contains(&g)) {
        let mae = match a.nodes.iter().find(|n| matches!(n.kind, NodeKind::Group) && n.name == GRUPO) {
            Some(n) => n.id,
            None => a.add_group(GRUPO, None),
        };
        let nome = fl.nome.clone();
        let g = a.add_group(&nome, Some(mae));
        // o nome da fileira já está tomado por ela mesma; o grupo é a mesma coisa na árvore
        if let Some(n) = a.node_mut(g) {
            n.name = nome;
        }
        fl.grupo = Some(g);
    } else if let Some(n) = fl.grupo.and_then(|g| a.node_mut(g)) {
        n.name.clone_from(&fl.nome);
    }
    let leve = match fl.leve {
        Leve::Auto => quer.len() >= LIMITE_LEVE,
        Leve::Sempre => true,
        Leve::Nunca => false,
    };
    let velhas: HashMap<(u16, u16, u8), Id> = fl.pecas.iter().filter(|p| vivos.contains(&p.id)).map(|p| ((p.linha, p.pos, p.item), p.id)).collect();
    let ficam: std::collections::HashSet<(u16, u16, u8)> = quer.iter().map(|q| q.chave).collect();
    let saem: std::collections::HashSet<Id> = velhas.iter().filter(|(k, _)| !ficam.contains(k)).map(|(_, id)| *id).collect();
    if !saem.is_empty() {
        a.tirar_nos(&saem);
    }
    let onde: HashMap<Id, usize> = a.nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
    fl.pecas = Vec::with_capacity(quer.len());
    for q in quer {
        let (linha, pos, item) = q.chave;
        let nome = if item == 0 { format!("{} {}", fl.nome, rotulo(linha, pos)) } else { format!("{} {}.{item}", fl.nome, rotulo(linha, pos)) };
        let nid = match velhas.get(&q.chave) {
            Some(nid) => {
                let n = &mut a.nodes[onde[nid]];
                (n.kind, n.simplificada, n.fixed) = (q.kind, leve, true);
                n.doc_uid.clear();
                *nid
            }
            None => {
                let nid = a.alloc();
                a.nodes.push(Node { id: nid, name: nome, number: 0, kind: q.kind, doc_uid: String::new(), parent: fl.grupo, placement: q.local, fixed: true, visible: true, mode: LoadMode::Editavel, color: None, simplificada: leve, fora_da_lista: false, comprado: None });
                nid
            }
        };
        fl.pecas.push(Instancia { linha, pos, item, id: nid, local: q.local });
    }
    // a face e as arestas podem ter sido relidas: a assinatura é a da regra que ficou
    fl.assinatura = assinar(&fl);
    if let Some(f) = a.fileiras.iter_mut().find(|f| f.id == id) {
        *f = fl;
    }
    acertar_recurso(a, id);
    Ok(true)
}

/// Série de furos da fileira: existe enquanto ela fura alguma peça. Com o painel aberto não muda.
fn acertar_recurso(a: &mut Assembly, id: Id) {
    let Some(fl) = a.fileira(id) else { return };
    if fl.em_edicao {
        return;
    }
    let alvos: Vec<Id> = if fl.furar { fl.atravessadas().into_iter().filter(|c| !fl.sem_furo.contains(c)).collect() } else { vec![] };
    let nome = fl.nome.clone();
    let i = a.features.iter().position(|f| matches!(&f.kind, AsmFeatKind::Serie(s) if s.eixo == furos::EixoFuro::Fileira { fileira: id }));
    match (i, alvos.is_empty()) {
        (Some(i), true) => {
            a.features.remove(i);
        }
        (Some(i), false) => {
            a.features[i].targets = alvos;
            a.features[i].name = nome;
        }
        (None, true) => {}
        (None, false) => {
            let f = a.add_feature(AsmFeatKind::Serie(SerieFuros::nova(furos::EixoFuro::Fileira { fileira: id }, "0")), alvos);
            if let Some(x) = a.features.iter_mut().find(|x| x.id == f) {
                x.name = nome;
            }
        }
    }
}

impl Assembly {
    pub fn fileira(&self, id: Id) -> Option<&Fileira> {
        self.fileiras.iter().find(|f| f.id == id)
    }

    pub fn fileira_mut(&mut self, id: Id) -> Option<&mut Fileira> {
        self.fileiras.iter_mut().find(|f| f.id == id)
    }

    /// Guarda a fileira com id e nome próprios. Quem chama roda [`sincronizar`] para ela aparecer.
    pub fn add_fileira(&mut self, mut f: Fileira) -> Id {
        f.id = self.alloc();
        f.nome = self.unique_pub(if f.nome.is_empty() { "Fileira" } else { &f.nome });
        let id = f.id;
        self.fileiras.push(f);
        id
    }

    /// Fileira e posição de que um componente faz parte.
    pub fn fileira_da_peca(&self, comp: Id) -> Option<(Id, u16, u16)> {
        self.fileiras.iter().find_map(|f| f.pecas.iter().find(|p| p.id == comp).map(|p| (f.id, p.linha, p.pos)))
    }

    /// Leva os prendedores para onde a peça da face está. É só uma composição por componente: roda a cada
    /// solução, e as contas pesadas ficam em [`sincronizar`].
    pub fn update_fileiras(&mut self) {
        if self.fileiras.is_empty() {
            return;
        }
        let mut lugar: HashMap<Id, Placement> = HashMap::new();
        for f in &self.fileiras {
            let Some(base) = self.node(f.comp).map(|n| n.placement) else { continue };
            lugar.extend(f.pecas.iter().map(|p| (p.id, base.then(&p.local))));
        }
        for n in &mut self.nodes {
            if let Some(pl) = lugar.get(&n.id) {
                n.placement = *pl;
            }
        }
    }

    fn tirar_nos(&mut self, ids: &std::collections::HashSet<Id>) {
        self.nodes.retain(|n| !ids.contains(&n.id));
        self.mates.retain(|m| !ids.contains(&m.a.comp) && !ids.contains(&m.b.comp));
        self.joints.retain(|j| !ids.contains(&j.a.comp) && !ids.contains(&j.b.comp));
        for r in &mut self.rigid {
            r.comps.retain(|c| !ids.contains(c));
        }
    }

    /// Parte das fileiras no apagar: a fileira (ou a peça da face) leva os prendedores e os furos; um
    /// prendedor só vira uma posição pulada; apagar os furos desliga o furar.
    pub(crate) fn apagar_na_fileira(&mut self, id: Id) {
        if let Some((f, linha, pos)) = self.fileira_da_peca(id) {
            let mut ids = std::collections::HashSet::new();
            if let Some(f) = self.fileira_mut(f) {
                f.definir_excecao(linha, pos, Some(Acao::Pular));
                ids = f.pecas.iter().filter(|p| (p.linha, p.pos) == (linha, pos)).map(|p| p.id).collect();
                f.pecas.retain(|p| (p.linha, p.pos) != (linha, pos));
                f.pontos.retain(|p| (p.linha, p.pos) != (linha, pos));
            }
            self.tirar_nos(&ids);
            return;
        }
        if let Some(AsmFeatKind::Serie(SerieFuros { eixo: furos::EixoFuro::Fileira { fileira }, .. })) = self.features.iter().find(|f| f.id == id).map(|f| f.kind.clone()) {
            if let Some(f) = self.fileira_mut(fileira) {
                f.furar = false;
            }
            return;
        }
        // a peça que saiu deixa de ser estação e de ter estágio próprio
        for f in &mut self.fileiras {
            f.estacoes.retain(|e| e.alvo != AlvoEstacao::Peca(id));
            f.estagio_pecas.retain(|x| x.0 != id);
        }
        let saem: Vec<Fileira> = self.fileiras.iter().filter(|f| f.id == id || f.comp == id).cloned().collect();
        for f in saem {
            let mut ids: std::collections::HashSet<Id> = f.pecas.iter().map(|p| p.id).collect();
            ids.extend(f.grupo.filter(|g| !self.nodes.iter().any(|n| n.parent == Some(*g) && !ids.contains(&n.id))));
            self.tirar_nos(&ids);
            self.features.retain(|x| !matches!(&x.kind, AsmFeatKind::Serie(s) if s.eixo == furos::EixoFuro::Fileira { fileira: f.id }));
            self.fileiras.retain(|x| x.id != f.id);
        }
    }
}

#[cfg(test)]
#[path = "fileiras_tests.rs"]
mod tests;
