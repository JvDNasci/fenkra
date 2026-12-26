// SPDX-License-Identifier: LGPL-2.1-or-later
//! O que a fileira ganhou depois da regra básica (B621, ADR 0151): estágio do furo, guias a mais,
//! preenchimento entre duas bordas, estações obrigatórias e edição por grupo.
//!
//! **Estação** é um lugar da guia onde tem de haver prendedor: o meio do contato de uma nervura ou de um
//! reforçador com a chapa, ou uma medida digitada. O passo recomeça em cada uma: o trecho entre duas
//! estações é dividido em partes iguais, nunca maiores que o passo pedido.

use super::*;

/// Linhas que cada guia pode ter. A chave da linha `l` da guia `g` é `g * LINHAS_POR_GUIA + l`: mudar a
/// quantidade de linhas não mexe nas chaves das outras guias.
pub const LINHAS_POR_GUIA: u16 = 50;

/// Diâmetro sugerido do furo piloto, em relação ao corpo. Escolha do programa, sem norma.
pub const PILOTO_SUGERIDO: f64 = 0.75;

/// Em que ponto da fabricação o furo está.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Estagio {
    #[default]
    Final,
    /// só o furo de guia, sem escareado; alarga-se na montagem
    Piloto,
}

/// Outra guia no mesmo recurso, com a sua distância.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct GuiaExtra {
    pub guia: Guia,
    pub distancia: String,
    #[serde(default)]
    pub outro_lado: bool,
}

/// Borda oposta: as linhas se repartem entre a guia e ela.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct SegundaBorda {
    pub guia: Guia,
    /// da borda oposta até a última linha (mm)
    pub distancia: String,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum AlvoEstacao {
    /// o meio do contato desta peça com a chapa, ao longo da linha
    Peca(Id),
    /// distância do começo da guia (mm)
    Medida(String),
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Estacao {
    pub alvo: AlvoEstacao,
    /// 0 põe um prendedor no eixo; acima de 0, um antes e um depois, a esta distância (mm)
    pub afastamento: String,
}

/// Parte da fileira que se edita de uma vez.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum AlvoGrupo {
    /// chave da linha
    Linha(u16),
    /// prendedores entre duas estações, sem os das estações; 0 é antes da primeira
    Trecho(u16),
    /// prendedores de uma estação, em todas as linhas
    Estacao(u16),
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum AcaoGrupo {
    Faz(Acao),
    /// passo próprio; vale nos trechos
    Passo(String),
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Grupo {
    pub alvo: AlvoGrupo,
    pub acao: AcaoGrupo,
}

/// Espaço da ferramenta de cravar ou apertar: um cilindro reto em cima do prendedor.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Acesso {
    pub diametro: String,
    pub altura: String,
    pub cabeca: bool,
    pub ponta: bool,
}

/// Nome de um prendedor na tela: linha e posição, com a guia na frente quando não é a primeira.
pub fn rotulo(linha: u16, pos: u16) -> String {
    let (g, l) = (linha / LINHAS_POR_GUIA, linha % LINHAS_POR_GUIA);
    if g == 0 {
        format!("{}.{:02}", l + 1, pos + 1)
    } else {
        format!("G{}-{}.{:02}", g + 1, l + 1, pos + 1)
    }
}

impl Fileira {
    pub fn estagio_da(&self, comp: Id) -> Estagio {
        self.estagio_pecas.iter().find(|x| x.0 == comp).map_or(self.estagio, |x| x.1)
    }

    /// Põe a peça num estágio. Igual ao da fileira não fica guardado.
    pub fn definir_estagio(&mut self, comp: Id, e: Estagio) {
        self.estagio_pecas.retain(|x| x.0 != comp);
        if e != self.estagio {
            self.estagio_pecas.push((comp, e));
        }
    }

    pub(super) fn tem_piloto(&self) -> bool {
        self.estagio == Estagio::Piloto || self.estagio_pecas.iter().any(|x| x.1 == Estagio::Piloto)
    }

    /// Ação que vale num prendedor: a dele vem antes das do grupo; entre grupos, a última.
    pub(super) fn acao_de(&self, linha: u16, pos: u16, lugar: &Lugar) -> Option<&Acao> {
        self.excecao(linha, pos).or_else(|| {
            self.grupos.iter().rev().find_map(|g| {
                let dentro = match g.alvo {
                    AlvoGrupo::Linha(l) => l == linha,
                    AlvoGrupo::Trecho(t) => lugar.estacao.is_none() && lugar.trecho == t,
                    AlvoGrupo::Estacao(e) => lugar.estacao == Some(e),
                };
                match &g.acao {
                    AcaoGrupo::Faz(a) if dentro => Some(a),
                    _ => None,
                }
            })
        })
    }

    /// Troca a regra de um grupo; `None` tira. Passo e ação do mesmo grupo convivem.
    pub fn definir_grupo(&mut self, alvo: AlvoGrupo, acao: AcaoGrupo) {
        self.tirar_grupo(alvo, matches!(acao, AcaoGrupo::Passo(_)));
        self.grupos.push(Grupo { alvo, acao });
    }

    pub fn tirar_grupo(&mut self, alvo: AlvoGrupo, passo: bool) {
        self.grupos.retain(|g| g.alvo != alvo || matches!(g.acao, AcaoGrupo::Passo(_)) != passo);
    }

    pub(super) fn passo_do_trecho(&self, trecho: u16) -> Option<&str> {
        self.grupos.iter().rev().find_map(|g| match &g.acao {
            AcaoGrupo::Passo(p) if g.alvo == AlvoGrupo::Trecho(trecho) => Some(p.as_str()),
            _ => None,
        })
    }

    /// Todas as medidas digitadas nos campos daqui, para achar os parâmetros que elas usam.
    pub(crate) fn expressoes_extras(&self) -> Vec<&String> {
        let mut v = vec![&self.piloto];
        v.extend(self.guias_extras.iter().map(|g| &g.distancia));
        v.extend(self.segunda.iter().map(|g| &g.distancia));
        v.extend(self.acesso.iter().flat_map(|x| [&x.diametro, &x.altura]));
        for e in &self.estacoes {
            v.push(&e.afastamento);
            if let AlvoEstacao::Medida(m) = &e.alvo {
                v.push(m);
            }
        }
        v.extend(self.grupos.iter().filter_map(|g| if let AcaoGrupo::Passo(p) = &g.acao { Some(p) } else { None }));
        v
    }

    /// Peças que servem de estação.
    pub(crate) fn pecas_de_estacao(&self) -> impl Iterator<Item = Id> + '_ {
        self.estacoes.iter().filter_map(|e| if let AlvoEstacao::Peca(c) = e.alvo { Some(c) } else { None })
    }

    /// Ids de peças guardados nos campos daqui.
    pub(crate) fn ids_extras(&mut self) -> Vec<&mut Id> {
        let mut v: Vec<&mut Id> = self.estagio_pecas.iter_mut().map(|x| &mut x.0).collect();
        v.extend(self.estacoes.iter_mut().filter_map(|e| if let AlvoEstacao::Peca(c) = &mut e.alvo { Some(c) } else { None }));
        v
    }
}

// ---------------------------------------------------------------- lugares

/// Um lugar na guia.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Lugar {
    pub s: f64,
    pub trecho: u16,
    pub estacao: Option<u16>,
}

/// Lugares de uma linha e os do meio, para a linha alternada.
pub(super) struct Lugares {
    pub pontos: Vec<Lugar>,
    pub meios: Vec<Lugar>,
}

/// Sem estação: a divisão corrida de sempre.
pub(super) fn corridos(ss: &[f64], passo: f64, fechada: bool) -> Lugares {
    let l = |s: f64| Lugar { s, trecho: 0, estacao: None };
    let quantos = if fechada { ss.len() } else { ss.len().saturating_sub(1) };
    Lugares { pontos: ss.iter().map(|s| l(*s)).collect(), meios: ss[..quantos].iter().map(|s| l(s + passo / 2.)).collect() }
}

/// Reparte a guia com um prendedor em cada lugar obrigatório. `obrigatorios` traz (lugar, estação,
/// largura da estação); `passo_de` dá o passo próprio de um trecho. Dentro da largura de uma estação não
/// entra nada: ali passa a alma da nervura. A ponta cede quando ficaria a menos de meio passo da estação.
pub(super) fn com_estacoes(l: f64, laco: bool, ini: f64, fim: f64, passo: f64, obrigatorios: &[(f64, u16, f64)], passo_de: &dyn Fn(u16) -> Result<Option<f64>, String>) -> Result<Lugares, String> {
    let mut nos: Vec<(f64, Option<u16>, f64)> = obrigatorios.iter().map(|x| (x.0, Some(x.1), x.2)).collect();
    nos.sort_by(|a, b| a.0.total_cmp(&b.0));
    nos.dedup_by(|b, a| b.0 - a.0 < 1e-6);
    let mut trecho = 0u16;
    if laco {
        if let Some(p) = nos.first().copied() {
            nos.push((p.0 + l, p.1, p.2));
        }
    } else {
        if nos.first().is_none_or(|p| p.0 - ini >= passo / 2.) {
            nos.insert(0, (ini, None, 0.));
        } else {
            // o trecho 0 continua sendo o de antes da primeira estação, mesmo vazio
            trecho = 1;
        }
        if nos.last().is_none_or(|u| l - fim - u.0 >= passo / 2.) {
            nos.push((l - fim, None, 0.));
        }
    }
    let mut r = Lugares { pontos: vec![], meios: vec![] };
    for w in nos.windows(2) {
        let ((a, ea, largura), (b, eb, _)) = (w[0], w[1]);
        r.pontos.push(Lugar { s: a, trecho, estacao: ea });
        if ea.is_some() && ea == eb && b - a <= largura + 1e-6 {
            continue;
        }
        let p = passo_de(trecho)?.unwrap_or(passo);
        if p <= 1e-6 {
            return Err("o passo precisa ser maior que zero".into());
        }
        if (b - a) / p > MAXIMO as f64 {
            return Err(format!("passo pequeno demais: passaria de {MAXIMO} prendedores numa linha"));
        }
        // o meio do contato é medido: um milésimo a mais não pode custar outro prendedor
        let n = ((b - a) / p - 1e-3).ceil().max(1.);
        let vao = (b - a) / n;
        for i in 0..n as usize {
            if i > 0 {
                r.pontos.push(Lugar { s: a + vao * i as f64, trecho, estacao: None });
            }
            r.meios.push(Lugar { s: a + vao * (i as f64 + 0.5), trecho, estacao: None });
        }
        trecho += 1;
    }
    if let (false, Some(u)) = (laco, nos.last()) {
        r.pontos.push(Lugar { s: u.0, trecho: trecho.saturating_sub(1), estacao: u.1 });
    }
    Ok(r)
}

// ---------------------------------------------------------------- borda oposta

impl Curva {
    /// Ponto da curva mais perto de `q`, com a tangente.
    pub(super) fn perto(&self, q: V3) -> (V3, V3) {
        let (mut melhor, mut s, mut antes) = (f64::MAX, 0., 0.);
        for p in &self.pedacos {
            let e = sub(p.b, p.a);
            let u = (dot(sub(q, p.a), e) / dot(e, e).max(1e-18)).clamp(0., 1.);
            let d = norm(sub(q, soma(p.a, e, u)));
            if d < melhor {
                (melhor, s) = (d, antes + u * p.l);
            }
            antes += p.l;
        }
        // a corda dá a partida; a tangente acerta o lugar na curva
        for _ in 0..3 {
            let (c, t) = self.em(s);
            s = (s + dot(sub(q, c), t)).clamp(0., self.total);
        }
        self.em(s)
    }
}

/// Quanto se anda sobre a face, de `q` na direção `m`, até a borda oposta. `None`: não chega nela.
pub(super) fn ate_a_borda(f: &Face, q: V3, n: V3, m: V3, borda: &Curva) -> Result<Option<f64>, String> {
    let (mut q, mut n, mut m, mut l) = (q, n, m, 0.);
    for volta in 0..60 {
        let (c, t) = borda.perto(q);
        let fora = unit(cross(n, t));
        let k = dot(m, fora);
        if k.abs() < 0.05 {
            return Ok(None);
        }
        // onde o caminho cruza a tangente da borda
        let d = dot(sub(c, q), fora) / k;
        if d.abs() < 1e-6 {
            return Ok(Some(l + d));
        }
        if volta == 0 && d < 0. {
            return Ok(None);
        }
        // nunca o passo inteiro: em cima da borda a face acaba e o caminho se perde
        let mut anda = 0.9 * d;
        let mut achou = None;
        for _ in 0..12 {
            let sentido = m.map(|x| x * anda.signum());
            if let Some((a, b, c)) = andar_com_direcao(f, q, n, sentido, anda.abs())? {
                achou = Some((a, b, c.map(|x| x * anda.signum())));
                break;
            }
            anda /= 2.;
        }
        let Some(novo) = achou else { return Ok(None) };
        (q, n, m) = novo;
        l += anda;
    }
    Ok(None)
}

// ---------------------------------------------------------------- contato das estações

/// Trechos da linha em que a peça `alvo` está no bloco preso contra a face. `amostras` são lugares da
/// linha com ponto e eixo; `exato` calcula um lugar qualquer.
pub(super) fn contatos(alvo: &Material, mats: &[Material], vao: f64, amostras: &[(f64, V3, V3)], exato: &dyn Fn(f64) -> Result<Option<(V3, V3)>, String>) -> Result<Vec<(f64, f64)>, String> {
    const PARTES: usize = 5;
    let toca = |q: V3, u: V3| -> bool {
        let todos = no_eixo(mats, q, u);
        bloco_da_pega(&todos, vao).filter(|b| b.0.ini.abs() < 0.05).is_some_and(|(a, b)| todos.iter().any(|t| t.comp == alvo.comp && t.ini >= a.ini - 1e-9 && t.fim <= b.fim + 1e-9))
    };
    let na_caixa = |q: V3, u: V3| alvo.na_caixa(alvo.para_ela.point(q), unit(alvo.para_ela.dir(u)));
    let mut fino: Vec<(f64, bool)> = vec![];
    for (i, a) in amostras.iter().enumerate() {
        fino.push((a.0, na_caixa(a.1, a.2) && toca(a.1, a.2)));
        let Some(b) = amostras.get(i + 1) else { break };
        for j in 1..PARTES {
            // entre duas amostras o ponto vai pela corda: serve para achar a peça, não para medir
            let k = j as f64 / PARTES as f64;
            let (q, u) = (soma(a.1, sub(b.1, a.1), k), unit(soma(a.2, sub(b.2, a.2), k)));
            fino.push((a.0 + (b.0 - a.0) * k, na_caixa(q, u) && toca(q, u)));
        }
    }
    let virada = |mut fora: f64, mut dentro: f64| -> Result<f64, String> {
        for _ in 0..16 {
            let meio = (fora + dentro) / 2.;
            if exato(meio)?.is_some_and(|(q, u)| toca(q, u)) {
                dentro = meio;
            } else {
                fora = meio;
            }
        }
        Ok((fora + dentro) / 2.)
    };
    let mut v = vec![];
    let mut inicio: Option<f64> = None;
    for (i, (s, sim)) in fino.iter().enumerate() {
        match (*sim, inicio) {
            (true, None) => inicio = Some(if i == 0 { *s } else { virada(fino[i - 1].0, *s)? }),
            (false, Some(a)) => {
                v.push((a, virada(*s, fino[i - 1].0)?));
                inicio = None;
            }
            _ => {}
        }
    }
    if let (Some(a), Some(u)) = (inicio, fino.last()) {
        v.push((a, u.0));
    }
    Ok(v)
}
