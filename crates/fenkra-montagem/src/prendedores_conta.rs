// SPDX-License-Identifier: LGPL-2.1-or-later
//! Verificação dos prendedores da montagem (B678): o que cada um pede, vindo de `prendedores`, contra o que
//! ele e as chapas aguentam.
//!
//! As fórmulas são as que o Fenkra já usa nas ligações de aço (`st_ligacoes`, NBR 8800), nas juntas rebitadas
//! (`st_rebites`, T.O. 1-1A-9) e no cálculo de parafuso (`calculo_projeto`, ISO 898-1). Aqui só se lê o
//! prendedor, se escolhe a conta e se guarda o pior caso. Falta de dado nunca vira aprovado: sai como não
//! verificada, com o motivo.

use crate::load::PartCache;
use crate::prendedores::{forcas, ler, nas_chapas, vezes, Forcas, Grupo, Livre, NasChapas, Pedido, Prendedor, Uniao};
use crate::*;
use fenkra_solidos::biblioteca::Biblioteca;
use fenkra_solidos::calculo_projeto::{area_tracao, classe_parafuso};
use fenkra_solidos::hardware;
use fenkra_solidos::st_ligacoes::{contato, interacao_tracao_cisalhamento, tracao, Parafuso, GAMA_A2};
use fenkra_solidos::st_rebites;
use fenkra_solidos::st_verifica_solda::Estado;
use std::collections::HashMap;
use std::path::Path;

/// Fator que leva a carga dada à de cálculo: o da ação variável na NBR 8800, o maior dos dois usuais.
pub const MAJORACAO: f64 = 1.5;
/// Força (N) abaixo da qual a conta não muda nada.
const NADA: f64 = 1e-3;

/// Medida (mm) que tira um dos dois limites de `contato` da conta, para mostrar cada um sozinho.
const LONGE: f64 = 1e9;

/// O que a biblioteca e as peças não dizem.
#[derive(Clone, Debug, Default)]
pub struct Dados {
    /// classe do parafuso ou liga do rebite
    pub classe: Option<String>,
    /// aperto por parafuso (N) e atrito entre as chapas
    pub aperto: Option<f64>,
    pub atrito: Option<f64>,
    /// material de uma peça no lugar do que ela traz: aço da tabela ou liga e têmpera ("6061-T6")
    pub materiais: HashMap<Id, String>,
    /// tensão de ruptura (MPa) de uma peça
    pub fu: HashMap<Id, f64>,
    /// majoração da carga; 0 = [`MAJORACAO`]
    pub majoracao: f64,
}

#[derive(Clone, Debug)]
pub struct Verificado {
    pub id: Id,
    pub nome: String,
    pub p: V3,
    pub u: V3,
    pub norma: String,
    pub tamanho: String,
    pub classe: Option<String>,
    pub estado: Estado,
    pub aproveitamento: Option<f64>,
    /// a conta que manda e o caso em que ela aconteceu
    pub manda: String,
    pub caso: String,
    /// maiores forças entre todos os casos (N), sem majorar
    pub corte: f64,
    pub tracao: f64,
    /// contas do pior caso
    pub contas: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sugestao {
    pub tamanho: String,
    pub aproveitamento: f64,
    /// é o tamanho que já está na montagem
    pub atual: bool,
    /// diâmetro do furo de passagem dele (mm), que é o que entrou na conta
    pub furo: f64,
}

#[derive(Clone, Debug)]
pub struct Relatorio {
    pub prendedores: Vec<Verificado>,
    pub forcas: Forcas,
    pub sugestao: Option<Sugestao>,
    /// por que não há sugestão
    pub sem_sugestao: Option<String>,
    pub avisos: Vec<String>,
    pub majoracao: f64,
}

impl Relatorio {
    /// Estado do conjunto: o pior dos prendedores.
    pub fn estado(&self) -> &Estado {
        let peso = |e: &Estado| match e {
            Estado::Reprovada => 2,
            Estado::NaoVerificada(_) => 1,
            Estado::Verificada => 0,
        };
        self.prendedores.iter().map(|p| &p.estado).max_by_key(|e| peso(e)).unwrap_or(&Estado::Verificada)
    }
    pub fn aproveitamento(&self) -> Option<f64> {
        self.prendedores.iter().filter_map(|p| p.aproveitamento).reduce(f64::max)
    }
}

/// Lê, acha as forças e verifica. É a porta única para o aplicativo e para os comandos.
#[allow(clippy::too_many_arguments)]
pub fn analisar(a: &Assembly, dir: &Path, cache: &mut PartCache, lib: &Biblioteca, grupo: Grupo, pedido: &Pedido, dados: &Dados) -> Result<Relatorio, String> {
    let mut dados = dados.clone();
    if let Grupo::Conjunto(id) = grupo {
        if let Some(c) = a.conjuntos.iter().find(|c| c.id == id) {
            dados.aperto = dados.aperto.or(c.aperto);
            dados.atrito = dados.atrito.or(c.atrito);
        }
    }
    let un = ler(a, dir, cache, lib, grupo, dados.classe.as_deref())?;
    let fo = forcas(a, dir, cache, &un, pedido)?;
    Ok(verificar(a, lib, &un, fo, &dados))
}

/// O prendedor com as medidas de um tamanho.
struct Medida {
    d: f64,
    passo: Option<f64>,
    liso: f64,
    /// raio do furo de passagem, para a peça sem furo desenhado
    raio: f64,
    /// quanto o raio do furo muda em relação ao desenhado
    furo: f64,
    /// maior furo de passagem (mm) do tamanho; ausente, o furo desenhado não é conferido
    furo_max: Option<f64>,
}

struct Conta<'a> {
    a: &'a Assembly,
    un: &'a Uniao,
    dados: &'a Dados,
    coef: f64,
    livres: HashMap<(usize, usize, [i64; 3]), (Option<Livre>, f64)>,
    avisos: Vec<String>,
}

/// O que se achou de um prendedor num caso.
#[derive(Default)]
struct Achado {
    contas: Vec<String>,
    pior: Option<(f64, String)>,
    falta: Vec<String>,
    corte: f64,
    tracao: f64,
}

impl Achado {
    /// `pede` de `aguenta`, em N.
    fn conta(&mut self, nome: String, pede: f64, aguenta: f64, como: String) {
        let k = pede / aguenta.max(1e-9);
        self.contas.push(format!("{nome}: {pede:.0} N de {aguenta:.0} N ({} %); {como}", por_cento(k)));
        self.ver(k, nome);
    }
    fn ver(&mut self, k: f64, nome: String) {
        if self.pior.as_ref().is_none_or(|p| k > p.0) {
            self.pior = Some((k, nome));
        }
    }
    fn faltou(&mut self, m: String) {
        if !self.falta.contains(&m) {
            self.falta.push(m);
        }
    }
}

/// Resistência à tração do parafuso (MPa) pela classe: na de aço, o número antes do ponto é a centésima parte
/// dela (ISO 898-1); na de aço inoxidável, os dois algarismos são a décima (ISO 3506-1).
pub fn fub_da_classe(classe: &str) -> Option<f64> {
    let c = classe.trim();
    if let Some((g, n)) = c.split_once('-') {
        let aco = g.starts_with(['A', 'C', 'F']) && g[1..].chars().all(|x| x.is_ascii_digit()) && g.len() == 2;
        return n.parse::<f64>().ok().filter(|x| aco && (45. ..=120.).contains(x)).map(|x| x * 10.);
    }
    let (n, y) = c.split_once('.')?;
    let (n, y) = (n.parse::<f64>().ok()?, y.parse::<f64>().ok()?);
    ((3. ..=12.).contains(&n) && (1. ..=9.).contains(&y)).then_some(n * 100.)
}

/// Liga da tabela de chapas para o nome do material do Fenkra.
fn liga_da_chapa(nome: &str) -> Option<&'static st_rebites::Chapa> {
    let n = match nome.trim() {
        "Alumínio 6061" => "6061-T6",
        "Alumínio 7075" => "7075-T6",
        "Alumínio 5052" => "5052-H32",
        x => x,
    };
    st_rebites::chapa_de(n)
}

impl Conta<'_> {
    fn material(&self, c: Id) -> &str {
        self.dados.materiais.get(&c).map_or_else(|| self.un.pecas.material(c), |m| m.as_str())
    }

    /// Material no caminho da força na chapa `j` do prendedor `i`, e a largura que cabe a ele. Guardado,
    /// porque num movimento a mesma direção volta muitas vezes.
    fn livre(&mut self, i: usize, j: usize, dir: V3) -> (Option<Livre>, f64) {
        let un = self.un;
        let p = &un.prendedores[i];
        let c = &p.chapas[j];
        let chave = (i, j, dir.map(|x| (x * 1e3).round() as i64));
        *self.livres.entry(chave).or_insert_with(|| {
            let o = [0, 1, 2].map(|k| p.p[k] + p.u[k] * (c.ini + c.fim) / 2.);
            (un.pecas.livre(c.comp, o, dir, p.u, p.d), un.pecas.largura(c.comp, o, dir, p.u, p.d))
        })
    }

    fn prendedor(&mut self, i: usize, m: &Medida, fs: &[V3]) -> Achado {
        let p = self.un.prendedores[i].clone();
        let mut r = Achado::default();
        // somando o que cada chapa recebe da cabeça para a ponta, sai o que passa em cada plano
        let (mut soma, mut planos) = ([0.; 3], vec![]);
        for (f, w) in fs.iter().zip(p.chapas.windows(2)) {
            soma = crate::prendedores::soma(soma, *f);
            let t = dot(soma, p.u);
            planos.push((norm(sub(soma, vezes(p.u, t))), t.max(0.), (w[0].fim + w[1].ini) / 2.));
        }
        r.corte = planos.iter().map(|x| x.0).fold(0., f64::max);
        r.tracao = planos.iter().map(|x| x.1).fold(0., f64::max);
        if let Some(max) = m.furo_max {
            self.furos(i, &p, m, max, &mut r);
        }
        if p.rebite {
            self.rebite(i, &p, m, fs, &planos, &mut r);
        } else {
            self.parafuso(i, &p, m, fs, &planos, &mut r);
        }
        r
    }

    /// Furo desenhado que não é o do prendedor: a cabeça não assenta, ou ele nem entra.
    fn furos(&mut self, i: usize, p: &Prendedor, m: &Medida, max: f64, r: &mut Achado) {
        let x = any_perp(p.u);
        for j in 0..p.chapas.len() {
            // rasgo comprido: vale a largura menor
            let raio = [x, crate::cross(p.u, x)].into_iter().filter_map(|e| self.livre(i, j, e).0?.furo).reduce(f64::min);
            // o furo em que o parafuso rosqueia é menor que ele
            let rosca = !p.rebite && p.porca.is_none() && j + 1 == p.chapas.len();
            if let Some(d) = raio.map(|x| 2. * x).filter(|d| *d > max + 0.5 || (!rosca && *d < m.d - 0.05)) {
                r.faltou(format!("o furo de {d:.1} mm em {} não serve para {}: o de passagem vai até {max:.1} mm", self.a.name_of(p.chapas[j].comp), p.tamanho));
            }
        }
    }

    fn parafuso(&mut self, i: usize, p: &Prendedor, m: &Medida, fs: &[V3], planos: &[(f64, f64, f64)], r: &mut Achado) {
        let k = self.coef;
        match p.classe.as_deref().map(|c| (c, fub_da_classe(c))) {
            None => r.faltou(format!("{} não traz a classe de resistência na biblioteca: informe a classe do parafuso", p.norma)),
            Some((c, None)) => r.faltou(format!("classe de parafuso '{c}' desconhecida")),
            Some((classe, Some(fub))) => {
                let mut junto: f64 = 0.;
                let ft_rd = {
                    // o menor entre os 75 % da norma e a área resistente da rosca
                    let na = tracao(m.d, fub, None);
                    m.passo.map_or(na, |q| na.min(area_tracao(m.d, q) * fub / GAMA_A2))
                };
                for (n, (v, t, z)) in planos.iter().enumerate() {
                    let rosca = *z >= m.liso;
                    let fv_rd = Parafuso { d: m.d, fub, rosca_no_plano: rosca, planos: 1 }.cisalhamento();
                    if *v > NADA {
                        let como = if rosca { "0,4·Ab·fub/γa2, rosca no plano de corte (NBR 8800)" } else { "0,5·Ab·fub/γa2, corpo liso no plano de corte (NBR 8800)" };
                        r.conta(format!("corte do parafuso no plano {}", n + 1), k * v, fv_rd, como.into());
                    }
                    junto = junto.max(interacao_tracao_cisalhamento(k * t, ft_rd, k * v, fv_rd));
                }
                if r.tracao > NADA {
                    r.conta("tração no parafuso".into(), k * r.tracao, ft_rd, "menor entre 0,75·Ab e a área da rosca, vezes fub/γa2 (NBR 8800)".into());
                    if r.corte > NADA {
                        r.contas.push(format!("tração com corte: {} % do limite; raiz da soma dos quadrados (NBR 8800)", por_cento(junto.sqrt())));
                        // a elipse cresce com o quadrado da carga: a raiz é o aproveitamento
                        r.ver(junto.sqrt(), "tração com corte".into());
                    }
                    match &p.porca {
                        None => r.faltou("o parafuso rosqueia na própria peça: o arrancamento da rosca não é calculado".into()),
                        Some((norma, None)) => r.faltou(format!("a porca {norma} não traz a classe na biblioteca: a tração não fecha")),
                        Some((norma, Some(c))) => {
                            let n = c.split(['.', ' ']).next().and_then(|x| x.parse::<f64>().ok());
                            if n.is_none_or(|n| n * 100. < fub) {
                                r.faltou(format!("a porca {norma} classe {c} é mais fraca que o parafuso {classe}"));
                            }
                        }
                    }
                }
                match (self.dados.aperto, self.dados.atrito) {
                    (Some(f0), Some(mi)) => {
                        for (v, t, _) in planos.iter().filter(|x| x.0 > NADA) {
                            r.conta("escorregamento entre as chapas".into(), k * v, mi * (f0 - k * t).max(0.), "atrito × aperto que sobra depois da tração".into());
                        }
                        match classe_parafuso(classe).zip(m.passo) {
                            Some((c, q)) => {
                                let sp = if m.d <= 16. { c.sp_ate_m16 } else { c.sp_acima_m16 };
                                r.conta("aperto contra a carga de prova".into(), f0, sp * area_tracao(m.d, q), "tensão de prova da classe × área da rosca (ISO 898-1)".into());
                            }
                            None => r.faltou(format!("sem a tensão de prova da classe {classe} para conferir o aperto")),
                        }
                    }
                    (None, None) => {}
                    _ => r.faltou("o escorregamento pede o aperto e o atrito juntos".into()),
                }
            }
        }
        for (j, f) in fs.iter().enumerate() {
            let c = &p.chapas[j];
            let no_plano = sub(*f, vezes(p.u, dot(*f, p.u)));
            let v = norm(no_plano);
            if v <= NADA {
                continue;
            }
            let (peca, t) = (self.a.name_of(c.comp), c.espessura());
            let Some(l) = self.livre(i, j, unit(no_plano)).0 else {
                r.faltou(format!("sem material em volta do furo em {peca}"));
                continue;
            };
            if l.furo.is_none() {
                self.avisar(format!("{peca} não tem o furo desenhado: valeu o diâmetro do prendedor mais a folga"));
            }
            let livre = l.livre - l.furo.map_or(m.raio, |_| m.furo);
            let nome = self.material(c.comp).to_string();
            let fu = self.dados.fu.get(&c.comp).copied().or_else(|| fenkra_simulacao::ruptura(&nome));
            if let Some(fu) = fu {
                r.conta(format!("esmagamento em {peca}"), k * v, contato(m.d, t, fu, LONGE), format!("2,4·d·t·fu/γa2, t = {t:.2} mm, fu = {fu:.0} MPa (NBR 8800)"));
                r.conta(format!("rasgo até a borda em {peca}"), k * v, contato(LONGE, t, fu, livre.max(0.)), format!("1,2·lf·t·fu/γa2, lf = {livre:.2} mm (NBR 8800)"));
            } else if let Some(ch) = liga_da_chapa(&nome) {
                let ed = (l.livre + l.furo.unwrap_or(0.)) / m.d;
                match ch.esmagamento(ed) {
                    Some((escoa, rompe)) => {
                        r.conta(format!("esmagamento em {peca}"), k * v, rompe * m.d * t, format!("{} com borda de {ed:.2}·d, ruptura (T.O. 1-1A-9)", ch.nome));
                        r.conta(format!("escoamento no furo em {peca}"), v, escoa * m.d * t, format!("{} com borda de {ed:.2}·d, carga sem majorar (T.O. 1-1A-9)", ch.nome));
                    }
                    None => r.faltou(format!("borda de {ed:.2}·d em {peca}: a tabela de esmagamento começa em 1,5·d")),
                }
                r.conta(format!("rasgo até a borda em {peca}"), k * v, ch.rasgo(t, livre), format!("2·t·lf·Fsu, lf = {livre:.2} mm, {} (T.O. 1-1A-9)", ch.nome));
            } else {
                r.faltou(format!("o material '{nome}' de {peca} não tem tensão de ruptura na tabela: informe o material ou `fu`"));
            }
        }
    }

    fn rebite(&mut self, i: usize, p: &Prendedor, m: &Medida, fs: &[V3], planos: &[(f64, f64, f64)], r: &mut Achado) {
        let Some(liga) = p.classe.clone() else {
            r.faltou(format!("{} não traz a liga do rebite: informe a classe (2117, 5056, 2017-T3 ou 2024-T31)", p.norma));
            return;
        };
        for (j, f) in fs.iter().enumerate() {
            let c = &p.chapas[j];
            let no_plano = sub(*f, vezes(p.u, dot(*f, p.u)));
            let v = norm(no_plano);
            let puxa = r.tracao;
            if v <= NADA && puxa <= NADA {
                continue;
            }
            let peca = self.a.name_of(c.comp);
            let lados = [j.checked_sub(1), Some(j)].into_iter().flatten().filter(|x| planos.get(*x).is_some_and(|q| q.0 > NADA)).count();
            let dir = if v > NADA { unit(no_plano) } else { any_perp(p.u) };
            let (Some(l), largura) = self.livre(i, j, dir) else {
                r.faltou(format!("sem material em volta do furo em {peca}"));
                continue;
            };
            let nome = self.material(c.comp).to_string();
            let junta = st_rebites::Junta {
                d: m.d,
                rebite: liga.clone(),
                chapa: liga_da_chapa(&nome).map_or(nome, |c| c.nome.to_string()),
                t: c.espessura(),
                planos: lados.clamp(1, 2) as u8,
                n: 1,
                borda: l.livre + l.furo.unwrap_or(0.),
                passo: largura,
                na_fila: 1,
                cabeca_escareada: p.escareada.filter(|_| j == 0),
                carga: v,
                tracao: 0.,
            };
            let x = st_rebites::verificar(&junta);
            r.contas.extend(x.contas.iter().map(|c| format!("{peca}: {c}")));
            if let Some(k) = x.aproveitamento {
                r.ver(k, x.manda);
            }
            if let Estado::NaoVerificada(m) = x.estado {
                r.faltou(m);
            }
            // folga de conta: até 1 % do corte que ele aguenta não é trabalhar puxado
            let aguenta = st_rebites::corte_do_rebite(&liga, m.d, c.espessura(), 1).unwrap_or(0.);
            if puxa > 0.01 * aguenta {
                r.faltou("tração no rebite não é calculada: rebite maciço não é para trabalhar puxado".into());
            }
        }
    }

    fn avisar(&mut self, m: String) {
        if !self.avisos.contains(&m) {
            self.avisos.push(m);
        }
    }

    /// Todos os casos para um prendedor: fica a conta do pior, e a falta de dado de qualquer um.
    fn todos(&mut self, i: usize, m: &Medida, casos: &[(String, NasChapas)]) -> (Achado, String) {
        let mut fica = Achado::default();
        let mut caso = String::new();
        for (nome, x) in casos {
            let r = self.prendedor(i, m, &x.forcas[i]);
            for f in r.falta {
                fica.faltou(f);
            }
            fica.corte = fica.corte.max(r.corte);
            fica.tracao = fica.tracao.max(r.tracao);
            if r.pior.as_ref().is_some_and(|p| fica.pior.as_ref().is_none_or(|q| p.0 > q.0)) || fica.contas.is_empty() {
                (fica.pior, fica.contas) = (r.pior.or(fica.pior), r.contas);
                caso = nome.clone();
            }
        }
        (fica, caso)
    }
}

/// Com uma casa até 10 %, para o número pequeno não virar zero.
fn por_cento(k: f64) -> String {
    let p = 100. * k;
    if p < 10. {
        format!("{p:.1}")
    } else {
        format!("{p:.0}")
    }
}

/// Raio do furo de passagem de um tamanho, pela folga do conjunto.
fn raio_do_furo(lib: &Biblioteca, familia: &str, tamanho: &str, folga: u8) -> Option<f64> {
    let fam = lib.familia(familia)?;
    let t = fam.tamanho(tamanho)?;
    let (a, b) = fam.faixa_furo(t)?;
    let d = match hardware::metric(tamanho).filter(|_| t.furo_min.is_none()) {
        Some(m) => m.clearance[folga.min(2) as usize],
        None => a + (b - a) * folga.min(2) as f64 / 2.,
    };
    Some(d / 2.)
}

pub fn verificar(a: &Assembly, lib: &Biblioteca, un: &Uniao, fo: Forcas, dados: &Dados) -> Relatorio {
    let coef = if dados.majoracao > 0. { dados.majoracao } else { MAJORACAO };
    let mut ct = Conta { a, un, dados, coef, livres: HashMap::new(), avisos: un.avisos.iter().chain(&fo.avisos).cloned().collect() };
    let mut motivos = fo.motivos.clone();
    if fo.casos.is_empty() {
        motivos.push("nenhum caso de carga deu resultado".into());
    } else if fo.casos.iter().flat_map(|c| &c.esforcos).all(|(f, m)| norm(*f) + norm(*m) < NADA) {
        // força nenhuma não é prova de que aguenta
        motivos.push("nenhuma carga passa pelo conjunto: ligue o peso, dê uma carga ou use o movimento".into());
    }
    let casos: Vec<(String, NasChapas)> = fo.casos.iter().map(|c| (if c.nome == "movimento" { format!("movimento em {:.3} s", c.t) } else { c.nome.clone() }, nas_chapas(un, &fo, c))).collect();
    for (sobra, tolera) in casos.iter().flat_map(|c| &c.1.sobras) {
        if *sobra > tolera + 1. {
            let m = "os prendedores estão numa linha só (ou é um só) e não seguram o momento que gira em torno dela: sem outra fila, a conta não fecha".to_string();
            if !motivos.contains(&m) {
                motivos.push(m);
            }
        } else if *sobra > 1. {
            ct.avisar("o momento pequeno da sobreposição das chapas ficou com elas, fora da conta dos prendedores".into());
        }
    }

    let mut prendedores = vec![];
    for (i, p) in un.prendedores.iter().enumerate().take(un.pedidos) {
        let m = Medida { d: p.d, passo: p.passo, liso: p.liso, raio: raio_do_furo(lib, &p.familia, &p.tamanho, p.folga).unwrap_or(p.d / 2.), furo: 0., furo_max: lib.familia(&p.familia).and_then(|f| f.faixa_furo(f.tamanho(&p.tamanho)?)).map(|x| x.1) };
        let (x, caso) = ct.todos(i, &m, &casos);
        let mut falta = motivos.clone();
        falta.extend(x.falta);
        let estado = match &x.pior {
            Some((k, _)) if *k > 1. + 1e-9 => Estado::Reprovada,
            _ if !falta.is_empty() => Estado::NaoVerificada(falta.join("; ")),
            _ => Estado::Verificada,
        };
        let mut contas = x.contas;
        if estado == Estado::Reprovada {
            contas.extend(falta);
        }
        prendedores.push(Verificado {
            id: p.id,
            nome: p.nome.clone(),
            p: p.p,
            u: p.u,
            norma: p.norma.clone(),
            tamanho: p.tamanho.clone(),
            classe: p.classe.clone(),
            estado,
            aproveitamento: x.pior.as_ref().map(|q| q.0),
            manda: x.pior.map_or(String::new(), |q| q.1),
            caso,
            corte: x.corte,
            tracao: x.tracao,
            contas,
        });
    }
    if prendedores.iter().any(|p| p.tracao > 0.01 * p.corte.max(1.)) {
        ct.avisar("o efeito de alavanca não está na conta: chapa fina que se abre perto do parafuso aumenta a tração nele".into());
    }

    let (sugestao, sem_sugestao) = match sugerir(lib, &mut ct, &casos, &motivos) {
        Ok(s) => (Some(s), None),
        Err(e) => (None, Some(e)),
    };
    let avisos = std::mem::take(&mut ct.avisos);
    Relatorio { prendedores, forcas: fo, sugestao, sem_sugestao, avisos, majoracao: coef }
}

/// Menor tamanho da mesma família em que todos os prendedores passam em todos os casos. O furo e a borda
/// livre acompanham a folga do tamanho novo.
fn sugerir(lib: &Biblioteca, ct: &mut Conta, casos: &[(String, NasChapas)], motivos: &[String]) -> Result<Sugestao, String> {
    if !motivos.is_empty() {
        return Err("sem sugestão de tamanho enquanto a carga não fecha".into());
    }
    let un = ct.un;
    let q = &un.prendedores[0];
    let fam = lib.familia(&q.familia).ok_or("família desconhecida")?;
    let mut ts: Vec<_> = fam.tamanhos.iter().filter(|t| t.bloqueado.is_none()).filter_map(|t| Some((t.diametro_nominal()?, t))).collect();
    ts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut falta = None;
    let avisos = ct.avisos.clone();
    for (d, t) in ts {
        let passo = t.valor("P");
        let mut pior: f64 = 0.;
        let mut passagem: f64 = 0.;
        let mut passa = true;
        for i in 0..un.pedidos {
            let p = &un.prendedores[i];
            let pega = p.chapas.last().map_or(0., |c| c.fim);
            // sem comprimento que atravesse as chapas, não serve
            let serie = fam.comprimentos_de(t);
            let furo = |x: &str| raio_do_furo(lib, &p.familia, x, p.folga);
            let (Some(novo), Some(velho)) = (furo(&t.designacao), furo(&p.tamanho)) else {
                passa = false;
                break;
            };
            if !serie.is_empty() && !serie.iter().any(|l| *l >= pega) {
                passa = false;
                break;
            }
            passagem = passagem.max(2. * novo);
            let igual = t.designacao == p.tamanho;
            let m = Medida { d, passo, liso: if igual { p.liso } else { 0. }, raio: novo, furo: if igual { 0. } else { novo - velho }, furo_max: None };
            let (x, _) = ct.todos(i, &m, casos);
            let k = x.pior.map_or(0., |k| k.0);
            pior = pior.max(k);
            if k > 1. + 1e-9 || !x.falta.is_empty() {
                falta = falta.or(x.falta.into_iter().next());
                passa = false;
                break;
            }
        }
        if passa {
            ct.avisos = avisos;
            return Ok(Sugestao { tamanho: t.designacao.clone(), aproveitamento: pior, atual: un.prendedores[..un.pedidos].iter().all(|p| p.tamanho == t.designacao), furo: passagem });
        }
    }
    ct.avisos = avisos;
    Err(match falta {
        Some(f) => format!("nenhum tamanho de {} fecha: {f}", fam.norma),
        None => format!("nenhum tamanho de {} aguenta: aumente a quantidade ou a espessura", fam.norma),
    })
}
