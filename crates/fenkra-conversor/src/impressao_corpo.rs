// SPDX-License-Identifier: LGPL-2.1-or-later
//! Corpo para impressão (B172, B166, B165, B120, B177, ADR 0142): a peça do projeto cortada, compensada e
//! aliviada, sem tocar no documento.
//!
//! A ordem importa. O corte vem primeiro, porque cada parte deita do seu jeito; furos e miolo vêm com a
//! parte já deitada, porque a gota aponta para cima; a contração vem por último e cresce tudo junto.

use crate::impressao::{CorpoNaMesa, OpcoesImpressao, PlanoImpressao};
use crate::ErroConv;
use fenkra_core::preparo_impressao::{CelulaImp, PreparoImpressao, TipoEncaixeImp};
use fenkra_malha::compensar::{compensar, cupom, escala, FuroTratado, OpcoesCompensar};
use fenkra_malha::dividir::{corta, dividir, Encaixe, TipoEncaixe};
use fenkra_malha::implicito::{preencher, Celula, OpcoesMiolo};
use fenkra_malha::impressao::{assentar, inversa_rigida};
use fenkra_malha::tmf_vigas::{self, PecaDeVigas};
use fenkra_malha::{cena::aplicar, compor, Andamento, Malha};
use fenkra_solidos::corpo_malha::CorpoColorido;
use std::path::Path;

/// Divisões da grade por célula do miolo.
const RESOLUCAO: usize = 16;

/// Miolo de uma parte pronta, com as malhas que o 3MF de vigas usa, no lugar do modelo.
#[derive(Clone, Debug, PartialEq)]
pub struct MioloFeito {
    pub fracao: f64,
    pub espessura: f64,
    /// volume da parte maciça e da parte leve, em mm³
    pub macico: f64,
    pub leve: f64,
    pub corpo: Malha,
    pub oca: Option<Malha>,
    pub vigas: Vec<[[f64; 3]; 2]>,
}

/// O que mudou da peça do projeto para esta parte.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Derivado {
    /// pino de encaixe impresso à parte
    pub pino: bool,
    /// furos mudados, com o centro no lugar do modelo
    pub furos: Vec<FuroTratado>,
    pub miolo: Option<MioloFeito>,
    /// textos para a tela, com tradução em `textos_impressao`
    pub avisos: Vec<&'static str>,
}

pub const SEM_LUGAR: &str = "Não houve lugar para todos os pinos pedidos: a seção é estreita ou rasa. Diminua o pino ou mude o corte.";
pub const CORTE_FORA: &str = "Um dos cortes não passa pela peça e foi ignorado.";
pub const SEM_FURO: &str = "Nenhum furo redondo mudou. Furo emendado em arredondamento não é reconhecido.";

struct Parte {
    malha: Malha,
    /// normal da face de corte, que é plana e vai bem na mesa
    base: Option<[f64; 3]>,
    pino: bool,
}

/// As partes que uma peça vira. `base` é a face que vai para a mesa quando não há corte.
pub(crate) fn derivar(c: CorpoColorido, base: [f64; 3], o: &OpcoesImpressao, p: &PreparoImpressao, andamento: &Andamento) -> Result<Vec<CorpoNaMesa>, ErroConv> {
    // booleana e miolo refazem os triângulos: a peça sai na cor que mais aparece
    let cor = c.partes.iter().max_by(|a, b| a.0.area().total_cmp(&b.0.area())).map_or([180; 3], |x| x.1);
    let inteira = fenkra_malha::juntar(c.partes.iter().map(|(m, _)| m)).soldada();
    let (partes, poupar, avisos) = cortar(inteira, p, andamento)?;
    let varias = partes.iter().filter(|x| !x.pino).count() > 1;
    let (mut n, mut pinos) = (0, 0);
    let mut saida = Vec::new();
    for parte in partes {
        andamento.conferir()?;
        let nome = if parte.pino {
            pinos += 1;
            format!("{} · pino {pinos}", c.nome)
        } else if varias {
            n += 1;
            format!("{} · parte {n}", c.nome)
        } else {
            c.nome.clone()
        };
        let ida = assentar(&parte.malha, parte.base.unwrap_or(base));
        let volta = inversa_rigida(&ida);
        let giro = |v: [f64; 3]| {
            let z = aplicar(&ida, [0.; 3]);
            let q = aplicar(&ida, v);
            [q[0] - z[0], q[1] - z[1], q[2] - z[2]]
        };
        let mut d = Derivado { pino: parte.pino, avisos: avisos.clone(), ..Default::default() };
        let mut malha = parte.malha.transformada(&ida);
        if !parte.pino {
            andamento.etapa("Compensando os furos");
            let opcoes = OpcoesCompensar { folga_furo: p.folga_furo, gota: p.gota, gota_de: p.gota_de, teto: o.balanco, contracao: p.contracao, poupar: poupar.iter().map(|(q, n)| (aplicar(&ida, *q), giro(*n))).collect() };
            (malha, d.furos) = compensar(&malha, &opcoes, andamento)?;
            if d.furos.is_empty() && (p.gota || p.folga_furo > 0.) {
                d.avisos.push(SEM_FURO);
            }
        }
        // a contração é a mesma conta para a peça, o miolo e as vigas
        let cresce = compor(&volta, &escala(&malha, p.contracao));
        if let Some(m) = p.miolo.filter(|_| !parte.pino) {
            let feito = preencher(&malha, &OpcoesMiolo { celula: celula(m.celula), tamanho: m.tamanho, fracao: m.cheio / 100., casca: m.casca, resolucao: RESOLUCAO }, andamento)?;
            let corpo = malha.transformada(&cresce);
            malha = feito.malha;
            d.miolo = Some(MioloFeito { fracao: feito.fracao, espessura: feito.espessura, macico: feito.macico, leve: feito.leve, corpo, oca: feito.oca.map(|x| x.transformada(&cresce)), vigas: feito.vigas.iter().map(|v| v.map(|q| aplicar(&cresce, q))).collect() });
        }
        for f in &mut d.furos {
            f.centro = aplicar(&cresce, f.centro);
        }
        let mut unida = malha.transformada(&cresce);
        unida.nome.clone_from(&nome);
        saida.push(CorpoNaMesa { coletor: c.coletor, nome, partes: vec![(unida.clone(), cor)], posicao: ida, unida, coube: false, conferencia: Default::default(), balanco: Default::default(), analise: Default::default(), derivado: Some(d) });
    }
    Ok(saida)
}

type Eixo = ([f64; 3], [f64; 3]);

/// Aplica os cortes um depois do outro. Devolve as partes, os eixos dos furos de encaixe, que já têm a
/// sua folga, e os avisos.
fn cortar(inteira: Malha, p: &PreparoImpressao, andamento: &Andamento) -> Result<(Vec<Parte>, Vec<Eixo>, Vec<&'static str>), ErroConv> {
    let e = &p.encaixe;
    let tipo = match e.tipo {
        TipoEncaixeImp::Liso => TipoEncaixe::Liso,
        TipoEncaixeImp::PinoSolto => TipoEncaixe::PinoSolto,
        TipoEncaixeImp::MachoFemea => TipoEncaixe::MachoFemea,
    };
    let encaixe = Encaixe { tipo, diametro: e.diametro, comprimento: e.comprimento, folga: e.folga, quantos: e.quantos as usize, parede: e.parede };
    let mut partes = vec![Parte { malha: inteira, base: None, pino: false }];
    let (mut soltos, mut eixos, mut avisos) = (Vec::new(), Vec::new(), Vec::new());
    for (i, c) in p.cortes.iter().enumerate() {
        andamento.etapa("Dividindo a peça");
        andamento.avisar(i as f64 / p.cortes.len() as f64);
        andamento.conferir()?;
        let k = c.normal.iter().map(|x| x * x).sum::<f64>().sqrt();
        if k < 1e-9 {
            return Err(ErroConv::Gravacao("o plano de corte precisa de uma direção".into()));
        }
        let n = c.normal.map(|x| x / k);
        let ponto = n.map(|x| x * c.posicao);
        let mut novas = Vec::new();
        let mut cortou = false;
        for parte in partes {
            if !corta(&parte.malha, ponto, n) {
                novas.push(parte);
                continue;
            }
            cortou = true;
            let d = dividir(&parte.malha, ponto, n, &encaixe)?;
            if tipo != TipoEncaixe::Liso && d.pinos.len() < encaixe.quantos && !avisos.contains(&SEM_LUGAR) {
                avisos.push(SEM_LUGAR);
            }
            // com o pino para fora, a face de corte não encosta na mesa
            let macho = tipo == TipoEncaixe::MachoFemea && !d.pinos.is_empty();
            eixos.extend(d.pinos.iter().map(|q| (*q, n)));
            soltos.extend(d.soltos.into_iter().map(|malha| Parte { malha, base: Some(n), pino: true }));
            let [atras, frente] = d.lados;
            novas.push(Parte { malha: atras, base: if macho { None } else { Some(n) }, pino: false });
            novas.push(Parte { malha: frente, base: Some(n.map(|x| -x)), pino: false });
        }
        if !cortou && !avisos.contains(&CORTE_FORA) {
            avisos.push(CORTE_FORA);
        }
        partes = novas;
    }
    partes.extend(soltos);
    Ok((partes, eixos, avisos))
}

fn celula(c: CelulaImp) -> Celula {
    match c {
        CelulaImp::Giroide => Celula::Giroide,
        CelulaImp::SchwarzP => Celula::SchwarzP,
        CelulaImp::Diamante => Celula::Diamante,
        CelulaImp::CorpoCentrado => Celula::CorpoCentrado,
        CelulaImp::Octeto => Celula::Octeto,
    }
}

/// Há miolo de vigas para o 3MF de treliça?
pub fn tem_vigas(plano: &PlanoImpressao) -> bool {
    plano.corpos.iter().any(|c| c.coube && c.derivado.as_ref().and_then(|d| d.miolo.as_ref()).is_some_and(|m| !m.vigas.is_empty()))
}

/// 3MF com o miolo como vigas, e não triângulos. Leva só as partes que têm vigas.
pub fn gravar_vigas(plano: &PlanoImpressao, nome: &str, caminho: &Path) -> Result<(), ErroConv> {
    let pecas: Vec<PecaDeVigas> = plano
        .corpos
        .iter()
        .filter(|c| c.coube)
        .filter_map(|c| {
            let m = c.derivado.as_ref()?.miolo.as_ref().filter(|m| !m.vigas.is_empty())?;
            Some(PecaDeVigas { nome: &c.nome, corpo: &m.corpo, oca: m.oca.as_ref(), vigas: &m.vigas, raio: m.espessura / 2., posicao: c.posicao })
        })
        .collect();
    if pecas.is_empty() {
        return Err(ErroConv::Gravacao("escolha um miolo de vigas para gravar a treliça".into()));
    }
    Ok(fenkra_malha::escrever(caminho, &tmf_vigas::gravar(&pecas, nome)?)?)
}

/// Grava o cupom de teste em STL.
pub fn gravar_cupom(caminho: &Path) -> Result<(), ErroConv> {
    let mut s = fenkra_malha::Cena { nome: "Cupom".into(), ..Default::default() };
    s.raiz_com(cupom()?);
    Ok(fenkra_malha::escrever(caminho, &fenkra_malha::stl::gravar(&s, true, 1.))?)
}
