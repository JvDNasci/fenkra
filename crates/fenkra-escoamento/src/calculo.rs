// SPDX-License-Identifier: LGPL-2.1-or-later
//! Da peça ao resultado: monta a grade, escolhe o passo de tempo, roda até parar de mudar e devolve os
//! números em unidades de engenharia, com as ressalvas.

use crate::geometria::{aberturas, perfil, Abertura, Superficie, V3};
use crate::nucleo::{no_plano, Boca, Lado, Nucleo, FORA};
use crate::{Controle, ErroEsc, Fluido};
use std::time::{Duration, Instant};

/// Maior Reynolds conferido por fora: esfera em 100 (ADR 0120). O comprimento é o diâmetro do círculo com
/// a mesma área de frente da peça.
pub const RE_MAX_FORA: f64 = 100.;
/// Menor Reynolds conferido por fora: abaixo dele as paredes do túnel pesam mais do que a tabela mostra.
pub const RE_MIN_FORA: f64 = 1.;
/// Maior Reynolds conferido por dentro: tubo em 100. O comprimento é o diâmetro da boca. Em 320, com 32
/// células, o tubo ficou instável (ADR 0120); a cavidade foi conferida até 1000, mas ela não tem entrada nem saída.
pub const RE_MAX_DENTRO: f64 = 100.;
/// Limite de células com fluido: perto de 800 MB.
pub const CELULAS_MAX: usize = 3_000_000;
/// Casas na caixa inteira do duto, com ou sem fluido (um byte cada, mais o mapa).
const CAIXA_MAX: usize = 40_000_000;
/// Menos células que isto na boca ou na frente da peça e os números não têm a precisão da tabela do ADR.
pub const CELULAS_NA_BOCA: f64 = 16.;
pub const CELULAS_NA_FRENTE: f64 = 10.;
/// Maior Reynolds medido na célula que os casos de conferência usaram.
const RE_NA_CELULA: f64 = 10.5;
/// Velocidade da entrada, em células por passo: baixa, para o fluido da rede não se comprimir.
const U_REDE: f64 = 0.08;
/// Viscosidade máxima da rede.
const NU_REDE: f64 = 0.15;

/// Folgas do túnel, em diâmetros da frente: antes da peça, depois dela e de cada lado.
const FOLGAS: [f64; 3] = [3., 5., 3.];

/// Por onde o fluido passa.
#[derive(Clone, Debug, PartialEq)]
pub enum Dominio {
    /// túnel em volta da peça, com a corrente ao longo de `eixo`; `sentido` é +1 ou −1
    Fora { eixo: usize, sentido: f64 },
    /// a peça é o duto; índices de [`Grade::aberturas`]
    Dentro { entrada: usize, saidas: Vec<usize> },
}

/// A peça na grade.
#[derive(Clone, Debug)]
pub struct Grade {
    pub origem: V3,
    /// lado da célula, em mm
    pub passo: f64,
    pub dims: [usize; 3],
    pub material: Vec<bool>,
    /// aberturas de um duto (vazio por fora)
    pub aberturas: Vec<Abertura>,
    /// por fora: eixo, sentido, área de frente (mm²)
    pub tunel: Option<(usize, f64, f64)>,
}

impl Grade {
    /// Túnel com lados sem atrito em volta da peça. `na_frente` é quantas células cabem no diâmetro
    /// equivalente da frente.
    pub fn tunel(s: &Superficie, eixo: usize, sentido: f64, na_frente: f64) -> Result<Grade, ErroEsc> {
        Self::tunel_com(s, eixo, sentido, na_frente, FOLGAS)
    }

    /// O mesmo com outras folgas entre a peça e o túnel, em diâmetros: antes, depois e de cada lado.
    pub fn tunel_com(s: &Superficie, eixo: usize, sentido: f64, na_frente: f64, folgas: [f64; 3]) -> Result<Grade, ErroEsc> {
        let (lo, hi) = conferir(s)?;
        let area = s.frente(eixo);
        let d = (4. * area / std::f64::consts::PI).sqrt();
        if !(d > 0. && na_frente > 0.) {
            return Err(ErroEsc::Incompleto("peça sem área de frente"));
        }
        let (mut de, mut ate) = (lo, hi);
        for k in 0..3 {
            let (antes, depois) = match (k == eixo, sentido > 0.) {
                (false, _) => (folgas[2], folgas[2]),
                (true, true) => (folgas[0], folgas[1]),
                (true, false) => (folgas[1], folgas[0]),
            };
            de[k] -= antes * d;
            ate[k] += depois * d;
        }
        let vol: f64 = (0..3).map(|k| ate[k] - de[k]).product();
        let passo = d / na_frente;
        let dims: [usize; 3] = std::array::from_fn(|k| ((ate[k] - de[k]) / passo).ceil() as usize);
        limite(vol / passo.powi(3), CELULAS_MAX)?;
        let origem = std::array::from_fn(|k| (de[k] + ate[k] - dims[k] as f64 * passo) / 2.);
        let material = s.material(origem, passo, dims).ok_or(ErroEsc::MalhaAberta)?;
        Ok(Grade { origem, passo, dims, material, aberturas: vec![], tunel: Some((eixo, sentido, area)) })
    }

    /// Miolo de um duto: a caixa da peça, com as aberturas achadas nos lados. `centros` são os pontos
    /// escolhidos (a entrada e depois as saídas); vazio, vale a [`Grade::sugestao`]. `na_menor` é quantas
    /// células cabem na seção mais estreita do caminho.
    pub fn duto(s: &Superficie, na_menor: f64, centros: &[V3]) -> Result<Grade, ErroEsc> {
        let (lo, hi) = conferir(s)?;
        let vol: f64 = (0..3).map(|k| hi[k] - lo[k]).product();
        // primeiro uma grade grossa, só para achar as aberturas e medir a garganta
        let grossa = Self::na_caixa(s, lo, hi, (vol / 1_500_000.).cbrt(), None)?;
        if grossa.aberturas.is_empty() {
            return Err(ErroEsc::SemBoca);
        }
        let Some(d) = grossa.dominio(centros) else { return Ok(grossa) };
        let menor = grossa.montar(&d)?.menor_secao * grossa.passo;
        let passo = menor / na_menor.max(1.);
        // o eixo da maior distância entre aberturas fica com um número inteiro de células
        let Dominio::Dentro { entrada, saidas } = &d else { return Ok(grossa) };
        let eixo = saidas.iter().chain([entrada]).map(|i| grossa.aberturas[*i].lado / 2).max_by(|a, b| (hi[*a] - lo[*a]).total_cmp(&(hi[*b] - lo[*b])));
        limite(vol / passo.powi(3), CAIXA_MAX)?;
        Self::na_caixa(s, lo, hi, passo, eixo)
    }

    /// Traduz os pontos escolhidos (a entrada e depois as saídas) para as aberturas desta grade. Sem
    /// pontos, sugere. `None` se um deles não cai em abertura nenhuma.
    pub fn dominio(&self, centros: &[V3]) -> Option<Dominio> {
        if centros.len() < 2 {
            return self.sugestao();
        }
        let v: Option<Vec<usize>> = centros
            .iter()
            .map(|c| {
                let d = |a: &Abertura| crate::geometria::norma(std::array::from_fn(|k| a.centro[k] - c[k]));
                (0..self.aberturas.len()).min_by(|a, b| d(&self.aberturas[*a]).total_cmp(&d(&self.aberturas[*b]))).filter(|i| d(&self.aberturas[*i]) < 0.5 * self.aberturas[*i].diametro)
            })
            .collect();
        let v = v?;
        (!v[1..].contains(&v[0])).then(|| Dominio::Dentro { entrada: v[0], saidas: v[1..].to_vec() })
    }

    fn na_caixa(s: &Superficie, lo: V3, hi: V3, passo: f64, exato: Option<usize>) -> Result<Grade, ErroEsc> {
        let passo = exato.map_or(passo, |k| (hi[k] - lo[k]) / ((hi[k] - lo[k]) / passo).ceil());
        let dims: [usize; 3] = std::array::from_fn(|k| (((hi[k] - lo[k]) / passo - 1e-6).ceil() as usize).max(1));
        let origem = std::array::from_fn(|k| (lo[k] + hi[k] - dims[k] as f64 * passo) / 2.);
        let material = s.material(origem, passo, dims).ok_or(ErroEsc::MalhaAberta)?;
        let aberturas = aberturas(s, &material, origem, passo, dims);
        Ok(Grade { origem, passo, dims, material, aberturas, tunel: None })
    }

    /// Maior abertura para entrar e, das que se ligam a ela, a maior para sair.
    pub fn sugestao(&self) -> Option<Dominio> {
        let mut ordem: Vec<usize> = (0..self.aberturas.len()).collect();
        ordem.sort_by(|a, b| self.aberturas[*b].area.total_cmp(&self.aberturas[*a].area));
        ordem.iter().find_map(|e| {
            let (cheio, _) = self.encher_de(*e).ok()?;
            let s = ordem.iter().find(|s| *s != e && cheio[self.casa(&self.aberturas[**s], 0)])?;
            Some(Dominio::Dentro { entrada: *e, saidas: vec![*s] })
        })
    }

    fn indice(&self, p: [usize; 3]) -> usize {
        p[0] + self.dims[0] * (p[1] + self.dims[1] * p[2])
    }

    /// Posição na caixa da casa `k` da abertura.
    fn casa(&self, a: &Abertura, k: usize) -> usize {
        let e = a.lado / 2;
        let (x, y) = ((e + 1) % 3, (e + 2) % 3);
        let mut p = [0; 3];
        p[e] = if a.lado % 2 == 0 { 0 } else { self.dims[e] - 1 };
        (p[x], p[y]) = (a.celulas[k] as usize % self.dims[x], a.celulas[k] as usize / self.dims[x]);
        self.indice(p)
    }

    /// Espalha a partir das casas `ini` pelo vazio, em camadas. Devolve o cheio e quantas casas tem cada camada.
    fn espalhar(&self, ini: Vec<usize>) -> (Vec<bool>, Vec<u32>, Vec<usize>) {
        let mut cheio = vec![false; self.material.len()];
        let mut camada = vec![0u32; self.material.len()];
        let mut conta = vec![];
        ini.iter().for_each(|i| cheio[*i] = true);
        let mut frente = ini;
        while !frente.is_empty() {
            let mut nova = vec![];
            for i in &frente {
                camada[*i] = conta.len() as u32;
                let p = [i % self.dims[0], i / self.dims[0] % self.dims[1], i / self.dims[0] / self.dims[1]];
                for k in 0..3 {
                    for v in [p[k].wrapping_sub(1), p[k] + 1] {
                        if v < self.dims[k] {
                            let mut q = p;
                            q[k] = v;
                            let j = self.indice(q);
                            if !cheio[j] && !self.material[j] {
                                cheio[j] = true;
                                nova.push(j);
                            }
                        }
                    }
                }
            }
            conta.push(frente.len());
            frente = nova;
        }
        (cheio, camada, conta)
    }

    /// Fluido alcançado pela abertura `e`, conferindo que ele não escapa da peça.
    #[allow(clippy::type_complexity)]
    fn encher_de(&self, e: usize) -> Result<(Vec<bool>, (Vec<u32>, Vec<usize>)), ErroEsc> {
        let a = &self.aberturas[e];
        let (cheio, camada, conta) = self.espalhar((0..a.celulas.len()).map(|k| self.casa(a, k)).collect());
        let bocas: std::collections::HashSet<(usize, u32)> = self.aberturas.iter().flat_map(|a| a.celulas.iter().map(|c| (a.lado, *c))).collect();
        for k in 0..3 {
            let (x, y) = ((k + 1) % 3, (k + 2) % 3);
            for j in 0..self.dims[x] * self.dims[y] {
                for lado in [2 * k, 2 * k + 1] {
                    let mut p = [0; 3];
                    p[k] = if lado % 2 == 0 { 0 } else { self.dims[k] - 1 };
                    (p[x], p[y]) = (j % self.dims[x], j / self.dims[x]);
                    if cheio[self.indice(p)] && !bocas.contains(&(lado, j as u32)) {
                        return Err(ErroEsc::Vaza);
                    }
                }
            }
        }
        Ok((cheio, (camada, conta)))
    }
}

fn conferir(s: &Superficie) -> Result<(V3, V3), ErroEsc> {
    let c = s.caixa().ok_or(ErroEsc::Incompleto("peça sem superfície"))?;
    if !s.fechada() || (0..3).any(|k| c.1[k] - c.0[k] <= 0.) {
        return Err(ErroEsc::MalhaAberta);
    }
    Ok(c)
}

fn limite(celulas: f64, maximo: usize) -> Result<(), ErroEsc> {
    if celulas > maximo as f64 {
        return Err(ErroEsc::GradeGrande { celulas: celulas as usize, maximo });
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pedido {
    pub dominio: Dominio,
    pub fluido: Fluido,
    /// m/s: da corrente livre ou a média na entrada
    pub velocidade: f64,
    /// com o Reynolds acima do limite, calcula no limite e devolve só o desenho
    pub so_desenho: bool,
    pub tempo_max: Duration,
}

/// Por que o número não merece confiança.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ressalva {
    /// o Reynolds pedido passa do limite; o desenho é do Reynolds `usado`
    SoDesenho { usado: f64 },
    /// por fora, abaixo de [`RE_MIN_FORA`]: a força sai alta por causa do túnel
    LentoDemais,
    /// não parou de mudar no tempo dado
    NaoEstabilizou,
    /// poucas células na menor seção
    GradeGrossa { celulas: f64 },
    /// fluido voltando pela saída: ela está perto demais de uma curva ou de um degrau
    RefluxoNaSaida,
}

#[derive(Clone, Debug, Default)]
pub struct Resultado {
    pub origem: V3,
    pub passo: f64,
    pub dims: [usize; 3],
    pub mapa: Vec<u32>,
    /// velocidade (m/s) e pressão em relação à saída (Pa) de cada célula com fluido
    pub campo: Vec<[f32; 4]>,
    pub(crate) sementes: Vec<(usize, usize, V3)>,
    pub veloc_max: f64,
    pub pressao: [f64; 2],
    /// Reynolds do pedido
    pub reynolds: f64,
    pub re_max: f64,
    /// comprimento usado no Reynolds, em mm
    pub comprimento: f64,
    /// por fora: força do fluido na peça (N)
    pub forca: V3,
    /// por fora: coeficiente de arrasto, pela área de frente
    pub arrasto: Option<f64>,
    /// por fora: fração da seção do túnel que a peça tapa
    pub bloqueio: f64,
    /// por dentro: pressão média na entrada menos a da saída (Pa)
    pub queda: Option<f64>,
    /// por dentro: L/min
    pub vazao: f64,
    /// diferença relativa entre o que entra e o que sai
    pub desvio_massa: f64,
    pub celulas: usize,
    pub passos: usize,
    pub segundos: f64,
    pub ressalvas: Vec<Ressalva>,
}

impl Resultado {
    /// Os números podem ser mostrados como resposta.
    pub fn vale(&self) -> bool {
        self.ressalvas.is_empty()
    }
}

/// O caso já na rede, pronto para rodar.
struct Montado {
    fluido: Vec<bool>,
    lados: [Lado; 6],
    bocas: Vec<Boca>,
    /// velocidade de partida, para entrada = 1
    partida: V3,
    /// comprimento do Reynolds, em células
    comprimento: f64,
    /// maior velocidade esperada para entrada = 1
    pico: f64,
    /// células da entrada e a vizinha para dentro (posições na caixa)
    entrada: Vec<(usize, usize)>,
    sementes: Vec<(usize, usize, V3)>,
    menor_secao: f64,
}

impl Grade {
    /// Diâmetro que entra no Reynolds (mm).
    pub fn comprimento(&self, d: &Dominio) -> Option<f64> {
        match d {
            Dominio::Fora { .. } => self.tunel.map(|t| (4. * t.2 / std::f64::consts::PI).sqrt()),
            Dominio::Dentro { entrada, .. } => self.aberturas.get(*entrada).map(|a| a.diametro),
        }
    }

    pub fn reynolds(&self, p: &Pedido) -> Option<f64> {
        Some(p.velocidade.abs() * self.comprimento(&p.dominio)? * 1e-3 / p.fluido.cinematica())
    }

    /// Conta células com fluido sem montar o caso (para a estimativa de memória).
    pub fn vazias(&self) -> usize {
        self.material.iter().filter(|m| !**m).count()
    }

    fn montar(&self, d: &Dominio) -> Result<Montado, ErroEsc> {
        let comprimento = self.comprimento(d).ok_or(ErroEsc::Incompleto("entrada"))? / self.passo;
        let meio = |p: [usize; 3]| -> V3 { std::array::from_fn(|k| self.origem[k] + (p[k] as f64 + 0.5) * self.passo) };
        let posicao = |i: usize| [i % self.dims[0], i / self.dims[0] % self.dims[1], i / self.dims[0] / self.dims[1]];
        let dentro = |i: usize, lado: usize| {
            let salto = [1, self.dims[0], self.dims[0] * self.dims[1]][lado / 2];
            if lado % 2 == 0 { i + salto } else { i - salto }
        };
        match d {
            Dominio::Fora { eixo, sentido } => {
                let (e, casas) = (*eixo, self.dims[(eixo + 1) % 3] * self.dims[(eixo + 2) % 3]);
                let (le, ls) = if *sentido > 0. { (2 * e, 2 * e + 1) } else { (2 * e + 1, 2 * e) };
                let mut lados: [Lado; 6] = std::array::from_fn(|_| Lado::Simetria);
                lados[le] = Lado::Bocas(vec![1; casas]);
                lados[ls] = Lado::Bocas(vec![2; casas]);
                // oco fechado da peça não tem fluido: só o que a entrada alcança
                let na = self.dims[(e + 1) % 3];
                let plano = Abertura { lado: le, centro: [0.; 3], area: 0., diametro: 0., celulas: (0..casas as u32).collect() };
                let ini: Vec<usize> = (0..casas).map(|k| self.casa(&plano, k)).collect();
                let (fluido, ..) = self.espalhar(ini.clone());
                let mut partida = [0.; 3];
                partida[e] = *sentido;
                Ok(Montado {
                    fluido,
                    lados,
                    bocas: vec![Boca::Entrada(vec![1.; casas]), Boca::Saida],
                    partida,
                    comprimento,
                    pico: 1.5,
                    entrada: ini.iter().map(|i| (*i, dentro(*i, le))).collect(),
                    sementes: ini.iter().enumerate().map(|(k, i)| (k % na, k / na, meio(posicao(*i)))).collect(),
                    menor_secao: comprimento,
                })
            }
            Dominio::Dentro { entrada, saidas } => {
                let ab = self.aberturas.get(*entrada).ok_or(ErroEsc::Incompleto("entrada"))?;
                if saidas.is_empty() || saidas.iter().any(|s| s == entrada || *s >= self.aberturas.len()) {
                    return Err(ErroEsc::Incompleto("saída"));
                }
                let (fluido, (camada, conta)) = self.encher_de(*entrada)?;
                let mut lados: [Lado; 6] = std::array::from_fn(|l| Lado::Bocas(vec![0; self.dims[(l / 2 + 1) % 3] * self.dims[(l / 2 + 2) % 3]]));
                let mut marcar = |a: &Abertura, k: u16| {
                    if let Lado::Bocas(v) = &mut lados[a.lado] {
                        a.celulas.iter().for_each(|c| v[*c as usize] = k);
                    }
                };
                let e = ab.lado / 2;
                let na = self.dims[(e + 1) % 3];
                let mut v = vec![0f32; na * self.dims[(e + 2) % 3]];
                let p = perfil(&ab.celulas, na);
                ab.celulas.iter().zip(&p).for_each(|(c, u)| v[*c as usize] = *u as f32);
                marcar(ab, 1);
                let mut bocas = vec![Boca::Entrada(v)];
                let mut perto = u32::MAX;
                for s in saidas {
                    let a = &self.aberturas[*s];
                    let i = self.casa(a, 0);
                    if !fluido[i] {
                        return Err(ErroEsc::SemPassagem);
                    }
                    perto = perto.min((0..a.celulas.len()).map(|k| camada[self.casa(a, k)]).min().unwrap_or(0));
                    bocas.push(Boca::Saida);
                    marcar(a, bocas.len() as u16);
                }
                // garganta: a camada mais estreita entre a entrada e a saída mais perto
                let aperto = conta[..=(perto as usize).min(conta.len() - 1)].iter().min().copied().unwrap_or(1) as f64;
                let razao = (ab.celulas.len() as f64 / aperto).max(1.);
                Ok(Montado {
                    fluido,
                    lados,
                    bocas,
                    partida: [0.; 3],
                    comprimento,
                    pico: 2.1 * razao,
                    entrada: (0..ab.celulas.len()).map(|k| { let i = self.casa(ab, k); (i, dentro(i, ab.lado)) }).collect(),
                    sementes: (0..ab.celulas.len()).map(|k| (ab.celulas[k] as usize % na, ab.celulas[k] as usize / na, meio(posicao(self.casa(ab, k))))).collect(),
                    menor_secao: comprimento.min((4. * aperto / std::f64::consts::PI).sqrt()),
                })
            }
        }
    }

    /// Calcula até o escoamento parar de mudar.
    pub fn resolver(&self, p: &Pedido, ctl: &Controle) -> Result<Resultado, ErroEsc> {
        let inicio = Instant::now();
        let bom = |v: f64| v.is_finite() && v > 0.;
        if !(bom(p.velocidade) && bom(p.fluido.densidade) && bom(p.fluido.viscosidade)) {
            return Err(ErroEsc::Incompleto("velocidade ou fluido"));
        }
        let re = self.reynolds(p).ok_or(ErroEsc::Incompleto("entrada"))?;
        let re_max = if self.tunel.is_some() { RE_MAX_FORA } else { RE_MAX_DENTRO };
        if re > re_max && !p.so_desenho {
            return Err(ErroEsc::ReynoldsAlto { re, maximo: re_max });
        }
        let usado = re.min(re_max);
        let m = self.montar(&p.dominio)?;
        limite(m.fluido.iter().filter(|x| **x).count() as f64, CELULAS_MAX)?;
        ctl.progresso(0.03);
        // velocidade da rede: a de sempre, menor se há garganta ou se o fluido é muito viscoso
        let mut u = U_REDE.min(0.16 / m.pico).min(NU_REDE * usado / m.comprimento);
        for _ in 0..3 {
            if ctl.cancelado() {
                return Err(ErroEsc::Cancelado);
            }
            match self.rodar(p, &m, u, usado, ctl, inicio)? {
                Some((n, estavel)) => return Ok(self.fechar(p, &m, &n, u, re, re_max, estavel, inicio)),
                None => u /= 2.,
            }
        }
        Err(ErroEsc::Instavel)
    }

    /// Anda no tempo. `None` se ficou instável; senão, a rede e se parou de mudar.
    fn rodar(&self, p: &Pedido, m: &Montado, u: f64, re: f64, ctl: &Controle, inicio: Instant) -> Result<Option<(Nucleo, bool)>, ErroEsc> {
        let bocas: Vec<Boca> = m.bocas.iter().map(|b| if let Boca::Entrada(v) = b { Boca::Entrada(v.iter().map(|x| x * u as f32).collect()) } else { Boca::Saida }).collect();
        let mut n = Nucleo::novo(self.dims, &m.fluido, &m.lados, &bocas, (u * m.comprimento / re) as f32);
        n.partida = (m.comprimento / u) as usize;
        if m.partida != [0.; 3] {
            n.encher(m.partida.map(|x| (x * u) as f32));
            n.partida = 1;
        }
        let estavel = estabilizar(&mut n, m.comprimento / u, 1e-4, |_, mudou| {
            if ctl.cancelado() {
                return Some(Parar::Cancelado);
            }
            // a mudança cai de 1 a 1e-4: a barra anda pelo logaritmo
            ctl.progresso(0.03 + 0.95 * (-mudou.max(1e-9).log10() / 4.).clamp(0., 1.));
            (inicio.elapsed() > p.tempo_max).then_some(Parar::Tempo)
        });
        match estavel {
            Fim::Estavel => Ok(Some((n, true))),
            Fim::Parou(Parar::Tempo) => Ok(Some((n, false))),
            Fim::Parou(Parar::Cancelado) => Err(ErroEsc::Cancelado),
            Fim::Instavel => Ok(None),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fechar(&self, p: &Pedido, m: &Montado, n: &Nucleo, u: f64, re: f64, re_max: f64, estavel: bool, inicio: Instant) -> Resultado {
        let dx = self.passo * 1e-3;
        // um passo da rede, em segundos, e a pressão que vale 1 na rede
        let dt = u * dx / p.velocidade;
        let (kv, kp) = (dx / dt, p.fluido.densidade * (dx / dt).powi(2));
        let rede = n.campo();
        let pressao_em = |i: usize| rede[n.mapa[i] as usize][3] as f64;
        // no plano da entrada: meia célula antes do centro da primeira
        let media = m.entrada.iter().map(|(a, b)| if m.fluido[*b] { 1.5 * pressao_em(*a) - 0.5 * pressao_em(*b) } else { pressao_em(*a) }).sum::<f64>() / m.entrada.len() as f64;
        let campo: Vec<[f32; 4]> = rede.iter().map(|c| [(c[0] as f64 * kv) as f32, (c[1] as f64 * kv) as f32, (c[2] as f64 * kv) as f32, (c[3] as f64 * kp) as f32]).collect();
        let veloc_max = campo.iter().map(|c| c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).fold(0., f32::max).sqrt() as f64;
        let faixa = campo.iter().fold([f64::MAX, f64::MIN], |a, c| [a[0].min(c[3] as f64), a[1].max(c[3] as f64)]);
        let [qe, qs] = n.vazoes();
        let mut r = Resultado {
            origem: self.origem,
            passo: self.passo,
            dims: self.dims,
            mapa: n.mapa.clone(),
            campo,
            sementes: m.sementes.clone(),
            veloc_max,
            pressao: faixa,
            reynolds: re,
            re_max,
            comprimento: m.comprimento * self.passo,
            desvio_massa: (qs / qe - 1.).abs(),
            celulas: n.n,
            passos: n.passos,
            ..Default::default()
        };
        if let Some((eixo, sentido, area)) = self.tunel {
            let kf = kp * dx * dx;
            r.forca = n.forca().map(|f| f * kf);
            let q = 0.5 * p.fluido.densidade * p.velocidade.powi(2) * area * 1e-6;
            r.arrasto = Some(r.forca[eixo] * sentido / q);
            r.bloqueio = area / (self.passo.powi(2) * m.entrada.len() as f64);
        } else {
            r.queda = Some(media * kp);
            let Dominio::Dentro { entrada, .. } = &p.dominio else { unreachable!("duto sem túnel") };
            r.vazao = p.velocidade * self.aberturas[*entrada].area * 1e-6 * 60_000.;
        }
        if re > re_max {
            r.ressalvas.push(Ressalva::SoDesenho { usado: re_max });
        }
        if self.tunel.is_some() && re < RE_MIN_FORA * 0.99 {
            r.ressalvas.push(Ressalva::LentoDemais);
        }
        if !estavel {
            r.ressalvas.push(Ressalva::NaoEstabilizou);
        }
        let minimo = if self.tunel.is_some() { CELULAS_NA_FRENTE } else { CELULAS_NA_BOCA };
        if m.menor_secao < minimo * 0.98 || re.min(re_max) * m.comprimento / m.menor_secao.powi(2) > RE_NA_CELULA {
            r.ressalvas.push(Ressalva::GradeGrossa { celulas: m.menor_secao });
        }
        if refluxo(n, &m.lados, &m.bocas) {
            r.ressalvas.push(Ressalva::RefluxoNaSaida);
        }
        r.segundos = inicio.elapsed().as_secs_f64();
        r
    }
}

/// Há fluido entrando pela saída.
fn refluxo(n: &Nucleo, lados: &[Lado; 6], bocas: &[Boca]) -> bool {
    let d = n.dims;
    (0..n.mapa.len()).filter(|i| n.mapa[*i] != FORA).any(|i| {
        let p = [i % d[0], i / d[0] % d[1], i / d[0] / d[1]];
        (0..6).any(|l| {
            let borda = if l % 2 == 0 { 0 } else { d[l / 2] - 1 };
            let Lado::Bocas(v) = &lados[l] else { return false };
            let boca = v[no_plano(d, l / 2, p)];
            p[l / 2] == borda && boca > 0 && matches!(bocas[boca as usize - 1], Boca::Saida) && {
                let u = n.celula(n.mapa[i] as usize);
                let fora = u[l / 2] * if l % 2 == 0 { -1. } else { 1. };
                fora < -0.02 * (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt().max(1e-6)
            }
        })
    })
}

pub enum Parar {
    Tempo,
    Cancelado,
}

pub enum Fim {
    Estavel,
    Instavel,
    Parou(Parar),
}

/// Roda até a velocidade mudar menos que `tolerancia` (relativa) a cada `tempo` passos, que é quanto o
/// fluido leva para andar um comprimento da peça. `olhar` recebe a mudança de agora e pode mandar parar.
pub fn estabilizar(n: &mut Nucleo, tempo: f64, tolerancia: f64, mut olhar: impl FnMut(&Nucleo, f64) -> Option<Parar>) -> Fim {
    let cada = (tempo / 2.).clamp(40., 400.) as usize;
    let mut antes = n.campo();
    let mut boas = 0;
    loop {
        for k in 0..cada {
            n.passo();
            // resposta rápida ao cancelar mesmo em grade grande
            if k % 16 == 0 {
                if let Some(p) = olhar(n, 1.) {
                    return Fim::Parou(p);
                }
            }
        }
        let agora = n.campo();
        let (mut d, mut t) = (0f64, 0f64);
        for (a, b) in agora.iter().zip(&antes) {
            for k in 0..3 {
                d += ((a[k] - b[k]) as f64).powi(2);
                t += (a[k] as f64).powi(2);
            }
        }
        let maior = agora.iter().map(|a| a[0].abs().max(a[1].abs()).max(a[2].abs())).fold(0., f32::max);
        if !d.is_finite() || !t.is_finite() || maior > 0.4 {
            return Fim::Instavel;
        }
        let mudou = (d / t.max(1e-300)).sqrt() * tempo / cada as f64;
        if let Some(p) = olhar(n, mudou) {
            return Fim::Parou(p);
        }
        antes = agora;
        boas = if n.passos > n.partida && mudou < tolerancia { boas + 1 } else { 0 };
        if boas >= 2 {
            return Fim::Estavel;
        }
    }
}
