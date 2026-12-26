// SPDX-License-Identifier: LGPL-2.1-or-later
//! B138: chicote elétrico: rota com ramais, lista de fios e prancha achatada.
//!
//! Como funciona: o chicote é um grafo. Os **nós** são pontos do espaço (conectores e derivações), os
//! **trechos** ligam dois nós por uma linha com cantos arredondados, e cada **fio** vai de um pino a
//! outro. O fio segue pelo caminho mais curto do grafo; o comprimento dele é a soma dos trechos (retas
//! mais arcos) e uma sobra em cada ponta. O feixe de um trecho é feito dos fios que passam nele.
//!
//! Diâmetro do feixe: `D = √(Σd² / ocupação)`, a área dos fios dividida pela fração do círculo que eles
//! ocupam. É estimativa: a ocupação (0,7 de partida) é um valor do programa, editável, sem norma por trás.
//! Com um fio é o próprio fio, e com dois é a soma dos dois.
//!
//! Prancha: o chicote é aberto num plano com cada trecho reto e no comprimento desenvolvido dele. O
//! caminho mais longo entre dois nós vira o tronco, na horizontal; os ramais saem no primeiro ângulo em
//! que não cruzam o que já está na prancha. Só dá para achatar uma árvore: com malha fechada a prancha é
//! recusada e o motivo diz qual trecho fecha a volta.
//!
//! O chicote mora nas propriedades da peça e aparece no 3D como linha; não vira sólido nem confere
//! colisão com o resto do modelo.

use crate::folha_rotulos::{escrever, tabela};
use crate::geo3d::{self, V3};
use crate::rota_tubo::{eixo_com_arcos, num};
use crate::st_dobra_corte::{Camada, Desenho};
use crate::st_dobra_maquina::{de_xyz, RotaXyz};
use fenkra_core::Document;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

const CHAVE: &str = "Fenkra: chicotes";

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct No {
    pub nome: String,
    pub pos: V3,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Trecho {
    /// nós das pontas (índices)
    pub a: usize,
    pub b: usize,
    /// pontos por onde o feixe passa entre os dois nós
    #[serde(default)]
    pub meio: Vec<V3>,
    /// raio de centro dos cantos (0 = canto vivo)
    #[serde(default)]
    pub raio: f64,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Conector {
    pub nome: String,
    pub no: usize,
    pub pinos: usize,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Fio {
    pub nome: String,
    /// conector e pino (a partir de 1) de cada ponta
    pub de: (String, usize),
    pub para: (String, usize),
    /// diâmetro com a isolação
    pub diametro: f64,
    #[serde(default)]
    pub cor: String,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Chicote {
    pub nome: String,
    pub nos: Vec<No>,
    pub trechos: Vec<Trecho>,
    pub conectores: Vec<Conector>,
    pub fios: Vec<Fio>,
    /// fração do círculo do feixe ocupada pelos fios
    pub ocupacao: f64,
    /// sobra de fio em cada ponta, para crimpar e refazer
    pub sobra: f64,
    /// menor raio de dobra, em diâmetros do feixe (0 = sem aviso)
    #[serde(default)]
    pub raio_min_x: f64,
}

impl Default for Chicote {
    fn default() -> Self {
        Chicote { nome: "Chicote".into(), nos: vec![], trechos: vec![], conectores: vec![], fios: vec![], ocupacao: 0.7, sobra: 25., raio_min_x: 0. }
    }
}

/// O que a janela mostra de cada trecho.
#[derive(Clone, PartialEq, Debug)]
pub struct Feixe {
    pub comprimento: f64,
    /// índices dos fios que passam
    pub fios: Vec<usize>,
    pub diametro: f64,
}

/// Comprimento de cada fio e o caminho dele (índices dos trechos).
#[derive(Clone, PartialEq, Debug)]
pub struct CaminhoFio {
    pub trechos: Vec<usize>,
    pub comprimento: f64,
}

/// Diâmetro estimado do feixe para fios de diâmetros `d`.
pub fn diametro_do_feixe(d: &[f64], ocupacao: f64) -> f64 {
    match d {
        [] => 0.,
        [a] => *a,
        [a, b] => a + b,
        _ => (d.iter().map(|x| x * x).sum::<f64>() / ocupacao).sqrt(),
    }
}

impl Chicote {
    /// Um chicote pequeno para começar: três conectores e uma derivação.
    pub fn exemplo() -> Chicote {
        let no = |n: &str, pos| No { nome: n.into(), pos };
        let con = |n: &str, no, pinos| Conector { nome: n.into(), no, pinos };
        let fio = |n: &str, de: (&str, usize), para: (&str, usize), diametro, cor: &str| Fio { nome: n.into(), de: (de.0.into(), de.1), para: (para.0.into(), para.1), diametro, cor: cor.into() };
        Chicote {
            nos: vec![no("A", [0., 0., 0.]), no("D1", [300., 0., 0.]), no("B", [600., 0., 0.]), no("C", [300., 100., 150.])],
            trechos: vec![Trecho { a: 0, b: 1, ..Default::default() }, Trecho { a: 1, b: 2, ..Default::default() }, Trecho { a: 1, b: 3, meio: vec![[300., 100., 0.]], raio: 20. }],
            conectores: vec![con("X1", 0, 3), con("X2", 2, 1), con("X3", 3, 2)],
            fios: vec![fio("F1", ("X1", 1), ("X2", 1), 2., "vermelho"), fio("F2", ("X1", 2), ("X3", 1), 1.5, "preto"), fio("F3", ("X1", 3), ("X3", 2), 1.5, "azul")],
            ..Default::default()
        }
    }

    fn pontos(&self, t: &Trecho) -> Result<Vec<V3>, String> {
        let no = |k: usize| self.nos.get(k).map(|n| n.pos).ok_or_else(|| format!("um trecho aponta para o nó {}, que não existe", k + 1));
        let mut v = vec![no(t.a)?];
        v.extend(&t.meio);
        v.push(no(t.b)?);
        Ok(v)
    }

    /// Nome do trecho pelos nós dele.
    pub fn nome_do_trecho(&self, k: usize) -> String {
        let n = |i: usize| self.nos.get(i).map_or("?", |n| n.nome.as_str());
        self.trechos.get(k).map_or(String::new(), |t| format!("{}–{}", n(t.a), n(t.b)))
    }

    /// Comprimento do trecho pela linha de centro: retas e arcos.
    pub fn comprimento(&self, k: usize) -> Result<f64, String> {
        let t = self.trechos.get(k).ok_or("trecho que não existe")?;
        let erro = |e: String| format!("trecho {}: {e}", self.nome_do_trecho(k));
        if t.a == t.b {
            return Err(erro("as duas pontas são o mesmo nó".into()));
        }
        if !t.raio.is_finite() || t.raio < 0. {
            return Err(erro("o raio não pode ser negativo".into()));
        }
        let pontos = self.pontos(t).map_err(erro)?;
        if pontos.iter().flatten().any(|v| !v.is_finite()) {
            return Err(erro("há coordenada que não é número".into()));
        }
        if pontos.windows(2).any(|w| geo3d::dist(w[0], w[1]) < 1e-6) {
            return Err(erro("dois pontos vizinhos coincidem".into()));
        }
        if t.raio == 0. {
            return Ok(pontos.windows(2).map(|w| geo3d::dist(w[0], w[1])).sum());
        }
        let raios = vec![t.raio; pontos.len() - 2];
        de_xyz(&RotaXyz { pontos, raios }).map(|r| r.desenvolvido()).map_err(erro)
    }

    /// Linhas do chicote para desenhar no 3D, uma por trecho que dá para traçar.
    pub fn linhas(&self) -> Vec<Vec<V3>> {
        self.trechos
            .iter()
            .filter_map(|t| {
                let p = self.pontos(t).ok()?;
                eixo_com_arcos(&p, &vec![t.raio; p.len() - 2]).ok()
            })
            .collect()
    }

    fn no_do_conector(&self, nome: &str) -> Option<&Conector> {
        self.conectores.iter().find(|c| c.nome == nome)
    }

    /// Caminho mais curto entre dois nós: os trechos, na ordem. `None` se não há ligação.
    fn caminho(&self, compr: &[f64], de: usize, para: usize) -> Option<(Vec<usize>, f64)> {
        let n = self.nos.len();
        let mut dist = vec![f64::INFINITY; n];
        let mut veio: Vec<Option<(usize, usize)>> = vec![None; n];
        let mut feito = vec![false; n];
        *dist.get_mut(de)? = 0.;
        while let Some(u) = (0..n).filter(|i| !feito[*i] && dist[*i].is_finite()).min_by(|a, b| dist[*a].total_cmp(&dist[*b])) {
            feito[u] = true;
            for (k, t) in self.trechos.iter().enumerate() {
                let v = if t.a == u { t.b } else if t.b == u { t.a } else { continue };
                if v < n && dist[u] + compr[k] < dist[v] {
                    dist[v] = dist[u] + compr[k];
                    veio[v] = Some((u, k));
                }
            }
        }
        let total = *dist.get(para)?;
        if !total.is_finite() {
            return None;
        }
        let (mut v, mut out) = (para, vec![]);
        while let Some((u, k)) = veio[v] {
            out.push(k);
            v = u;
        }
        out.reverse();
        Some((out, total))
    }

    fn comprimentos(&self) -> Result<Vec<f64>, String> {
        (0..self.trechos.len()).map(|k| self.comprimento(k)).collect()
    }

    /// Caminho e comprimento de corte de cada fio, com a sobra nas duas pontas. Fio sem ligação ou com
    /// conector que não existe é erro, com o nome dele.
    pub fn caminhos(&self) -> Result<Vec<CaminhoFio>, String> {
        let compr = self.comprimentos()?;
        if !self.sobra.is_finite() || self.sobra < 0. {
            return Err("a sobra nas pontas não pode ser negativa".into());
        }
        self.fios
            .iter()
            .map(|f| {
                let no = |p: &(String, usize)| self.no_do_conector(&p.0).map(|c| c.no).ok_or_else(|| format!("fio {}: o conector «{}» não existe", f.nome, p.0));
                let (a, b) = (no(&f.de)?, no(&f.para)?);
                let (trechos, l) = self.caminho(&compr, a, b).ok_or_else(|| format!("fio {}: não há trecho que ligue «{}» a «{}»", f.nome, f.de.0, f.para.0))?;
                Ok(CaminhoFio { trechos, comprimento: l + 2. * self.sobra })
            })
            .collect()
    }

    /// Comprimento, fios e diâmetro de cada trecho.
    pub fn feixes(&self) -> Result<Vec<Feixe>, String> {
        if !(self.ocupacao > 0. && self.ocupacao <= 1.) {
            return Err("a ocupação do feixe fica entre 0 e 1 (0,7 é o valor de partida)".into());
        }
        if let Some(f) = self.fios.iter().find(|f| !f.diametro.is_finite() || f.diametro <= 0.) {
            return Err(format!("fio {}: digite o diâmetro com a isolação", f.nome));
        }
        let (compr, caminhos) = (self.comprimentos()?, self.caminhos()?);
        Ok(compr
            .into_iter()
            .enumerate()
            .map(|(k, comprimento)| {
                let fios: Vec<usize> = (0..self.fios.len()).filter(|i| caminhos[*i].trechos.contains(&k)).collect();
                let d: Vec<f64> = fios.iter().map(|i| self.fios[*i].diametro).collect();
                Feixe { comprimento, diametro: diametro_do_feixe(&d, self.ocupacao), fios }
            })
            .collect())
    }

    /// O que a pessoa precisa olhar. Erro que impede a conta vem sozinho.
    pub fn avisos(&self) -> Vec<String> {
        let feixes = match self.feixes() {
            Ok(f) => f,
            Err(e) => return vec![e],
        };
        let mut out = vec![];
        let mut nomes = HashSet::new();
        for c in &self.conectores {
            if !nomes.insert(c.nome.as_str()) {
                out.push(format!("há dois conectores com o nome «{}»: os fios vão para o primeiro", c.nome));
            }
            if c.no >= self.nos.len() {
                out.push(format!("o conector «{}» está num nó que não existe", c.nome));
            }
        }
        let mut usados: BTreeMap<(&str, usize), &str> = BTreeMap::new();
        for f in &self.fios {
            for p in [&f.de, &f.para] {
                let pinos = self.no_do_conector(&p.0).map_or(0, |c| c.pinos);
                if p.1 == 0 || p.1 > pinos {
                    out.push(format!("fio {}: o conector «{}» não tem o pino {}", f.nome, p.0, p.1));
                } else if let Some(outro) = usados.insert((p.0.as_str(), p.1), f.nome.as_str()) {
                    out.push(format!("o pino {} de «{}» recebe os fios {outro} e {}", p.1, p.0, f.nome));
                }
            }
        }
        for (k, (t, x)) in self.trechos.iter().zip(&feixes).enumerate() {
            if x.fios.is_empty() {
                out.push(format!("trecho {}: nenhum fio passa por ele", self.nome_do_trecho(k)));
            }
            if self.raio_min_x > 0. && !t.meio.is_empty() && t.raio < self.raio_min_x * x.diametro - 1e-9 {
                out.push(format!("trecho {}: raio de {:.1} mm abaixo de {} vezes o feixe ({:.1} mm)", self.nome_do_trecho(k), t.raio, num(self.raio_min_x), self.raio_min_x * x.diametro));
            }
        }
        out
    }

    /// Lista de material: conectores e o total de cada fio (cor e diâmetro), em (quantidade, descrição).
    pub fn material(&self) -> Result<Vec<(String, String)>, String> {
        let caminhos = self.caminhos()?;
        let mut out: Vec<(String, String)> = self.conectores.iter().map(|c| ("1".into(), format!("Conector {} de {} pinos", c.nome, c.pinos))).collect();
        let mut fios: BTreeMap<(String, String), f64> = BTreeMap::new();
        for (f, c) in self.fios.iter().zip(&caminhos) {
            *fios.entry((num(f.diametro), f.cor.trim().to_string())).or_default() += c.comprimento;
        }
        out.extend(fios.into_iter().map(|((d, cor), l)| (format!("{:.3} m", l / 1000.), format!("Fio de {d} mm {cor}").trim().to_string())));
        Ok(out)
    }

    /// Lista de fios em texto separado por ponto e vírgula, com o comprimento de corte no fim.
    pub fn csv(&self) -> Result<String, String> {
        let caminhos = self.caminhos()?;
        let mut s = String::from("fio;conector de;pino de;conector para;pino para;diametro;cor;comprimento\n");
        for (f, c) in self.fios.iter().zip(&caminhos) {
            let campos = [&f.nome, &f.de.0, &f.para.0, &f.cor];
            if let Some(ruim) = campos.iter().find(|t| t.contains([';', '\n', '\r'])) {
                return Err(format!("fio {}: tire o ponto e vírgula ou a quebra de linha de «{ruim}»", f.nome));
            }
            s += &format!("{};{};{};{};{};{};{};{:.1}\n", f.nome, f.de.0, f.de.1, f.para.0, f.para.1, num(f.diametro), f.cor, c.comprimento);
        }
        Ok(s)
    }

    /// Lê a lista de fios (o formato de `csv`; a coluna do comprimento é ignorada, porque ele sai da
    /// rota). Aceita vírgula decimal. Erra com o número da linha e não muda nada pela metade.
    pub fn fios_de_csv(texto: &str) -> Result<Vec<Fio>, String> {
        let mut out = vec![];
        for (n, l) in texto.trim_start_matches('\u{feff}').lines().enumerate() {
            let c: Vec<&str> = l.split(';').map(str::trim).collect();
            if l.trim().is_empty() || (n == 0 && c[0].eq_ignore_ascii_case("fio")) {
                continue;
            }
            let erro = |t: &str| format!("linha {}: {t}", n + 1);
            if c.len() < 6 {
                return Err(erro("faltam colunas; a ordem é fio; conector de; pino de; conector para; pino para; diâmetro; cor"));
            }
            let pino = |t: &str| t.parse::<usize>().ok().filter(|p| *p > 0).ok_or_else(|| erro(&format!("«{t}» não é um número de pino")));
            let diametro = c[5].replace(',', ".").parse::<f64>().ok().filter(|d| d.is_finite() && *d > 0.).ok_or_else(|| erro(&format!("«{}» não é um diâmetro", c[5])))?;
            out.push(Fio { nome: c[0].into(), de: (c[1].into(), pino(c[2])?), para: (c[3].into(), pino(c[4])?), diametro, cor: c.get(6).copied().unwrap_or("").into() });
        }
        if out.is_empty() {
            return Err("o arquivo não tem nenhum fio".into());
        }
        Ok(out)
    }

    /// Posição de cada nó na prancha, em milímetros reais.
    pub fn achatar(&self) -> Result<Vec<[f64; 2]>, String> {
        let compr = self.comprimentos()?;
        let n = self.nos.len();
        if n < 2 || self.trechos.is_empty() {
            return Err("o chicote precisa de ao menos um trecho".into());
        }
        // árvore: cada trecho liga dois grupos que ainda não se tocavam
        let mut grupo: Vec<usize> = (0..n).collect();
        for (k, t) in self.trechos.iter().enumerate() {
            let (a, b) = (grupo[t.a], grupo[t.b]);
            if a == b {
                return Err(format!("o trecho {} fecha uma volta: a prancha só abre chicote sem malha", self.nome_do_trecho(k)));
            }
            grupo.iter_mut().filter(|g| **g == b).for_each(|g| *g = a);
        }
        if let Some(k) = (0..n).find(|k| grupo[*k] != grupo[0]) {
            return Err(format!("o nó «{}» está solto: ligue-o por um trecho ou apague-o", self.nos[k].nome));
        }
        // tronco: o maior caminho entre dois nós
        let mut tronco: (Vec<usize>, f64, usize) = (vec![], -1., 0);
        for a in 0..n {
            for b in a + 1..n {
                if let Some((t, l)) = self.caminho(&compr, a, b).filter(|(_, l)| *l > tronco.1 + 1e-9) {
                    tronco = (t, l, a);
                }
            }
        }
        let mut pos: Vec<Option<[f64; 2]>> = vec![None; n];
        let mut dir = vec![0f64; n];
        let mut postos: Vec<(usize, usize)> = vec![];
        let mut fila = vec![tronco.2];
        pos[tronco.2] = Some([0., 0.]);
        let (mut u, mut x) = (tronco.2, 0.);
        for k in &tronco.0 {
            let t = &self.trechos[*k];
            let v = if t.a == u { t.b } else { t.a };
            x += compr[*k];
            pos[v] = Some([x, 0.]);
            postos.push((u, v));
            fila.push(v);
            u = v;
        }
        // ramais, do tronco para fora
        let mut i = 0;
        while i < fila.len() {
            let u = fila[i];
            i += 1;
            for (k, t) in self.trechos.iter().enumerate() {
                let v = if t.a == u { t.b } else if t.b == u { t.a } else { continue };
                let (Some(p), None) = (pos[u], pos[v]) else { continue };
                let livre = |q: [f64; 2]| {
                    postos.iter().all(|(a, b)| {
                        let (Some(pa), Some(pb)) = (pos[*a], pos[*b]) else { return true };
                        if *a == u || *b == u {
                            // mesmo nó: basta abrir ao menos 20°
                            let o = if *a == u { pb } else { pa };
                            let (d, e) = ([o[0] - p[0], o[1] - p[1]], [q[0] - p[0], q[1] - p[1]]);
                            (d[0] * e[0] + d[1] * e[1]) / (d[0].hypot(d[1]) * e[0].hypot(e[1])) < 20f64.to_radians().cos()
                        } else {
                            distancia(p, q, pa, pb) > 0.02 * compr[k].min(200.)
                        }
                    })
                };
                let alvo = |g: f64| {
                    let a = (dir[u] + g).to_radians();
                    [p[0] + compr[k] * a.cos(), p[1] + compr[k] * a.sin()]
                };
                // em frente primeiro: no tronco esse lado já está ocupado
                let base = [0., 60., -60., 90., -90., 45., -45., 30., -30., 75., -75., 120., -120., 105., -105., 135., -135., 150., -150.];
                let g = base.into_iter().find(|g| livre(alvo(*g))).ok_or_else(|| format!("não achei lugar na prancha para o ramal {} sem cruzar outro", self.nome_do_trecho(k)))?;
                let q = alvo(g);
                dir[v] = dir[u] + g;
                pos[v] = Some(q);
                postos.push((u, v));
                fila.push(v);
            }
        }
        Ok(pos.into_iter().map(Option::unwrap_or_default).collect())
    }

    /// Prancha achatada na escala 1:`escala`, com cotas reais, lista de fios e lista de material.
    pub fn prancha(&self, escala: f64) -> Result<Desenho, String> {
        if !escala.is_finite() || escala <= 0. {
            return Err("a escala precisa ser maior que zero (1 = tamanho real)".into());
        }
        let (pos, feixes, caminhos, material) = (self.achatar()?, self.feixes()?, self.caminhos()?, self.material()?);
        let p: Vec<[f64; 2]> = pos.iter().map(|q| [q[0] / escala, q[1] / escala]).collect();
        let mut d = Desenho { titulo: format!("Prancha do chicote · {}", self.nome), ..Default::default() };
        for (t, f) in self.trechos.iter().zip(&feixes) {
            let (a, b) = (p[t.a], p[t.b]);
            d.linha(Camada::Marcacao, a, b, true);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            let m = f.diametro / 2. / escala;
            let v = [-(b[1] - a[1]) / l * m, (b[0] - a[0]) / l * m];
            if m > 0. {
                d.poli(Camada::Contorno, vec![[a[0] + v[0], a[1] + v[1]], [b[0] + v[0], b[1] + v[1]], [b[0] - v[0], b[1] - v[1]], [a[0] - v[0], a[1] - v[1]]], true);
            }
        }
        for c in self.conectores.iter().filter(|c| c.no < p.len()) {
            let q = p[c.no];
            d.retangulo(Camada::Dobra, q[0] - 3., q[1] - 3., q[0] + 3., q[1] + 3.);
        }
        let mut livres = true;
        for c in self.conectores.iter().filter(|c| c.no < p.len()) {
            livres &= escrever(&mut d, p[c.no], 3., &c.nome);
        }
        for (k, n) in self.nos.iter().enumerate().filter(|(k, _)| !self.conectores.iter().any(|c| c.no == *k)) {
            livres &= escrever(&mut d, p[k], 2.5, &n.nome);
        }
        for (t, f) in self.trechos.iter().zip(&feixes) {
            let meio = [(p[t.a][0] + p[t.b][0]) / 2., (p[t.a][1] + p[t.b][1]) / 2.];
            livres &= escrever(&mut d, meio, 2.5, &format!("{:.1} · feixe {:.1}", f.comprimento, f.diametro));
        }
        let (lo, hi) = d.caixa();
        d.texto(Camada::Cota, [lo[0], hi[1] + 6.], 4., format!("{} · escala 1:{}", self.nome, num(escala)));
        // tabelas embaixo do desenho, lado a lado
        let y = lo[1] - 16.;
        d.texto(Camada::Cota, [lo[0], y + 2.5], 2.8, "Lista de fios");
        let fios: Vec<Vec<String>> = self
            .fios
            .iter()
            .zip(&caminhos)
            .map(|(f, c)| vec![f.nome.clone(), format!("{}:{}", f.de.0, f.de.1), format!("{}:{}", f.para.0, f.para.1), num(f.diametro), f.cor.clone(), format!("{:.1}", c.comprimento)])
            .collect();
        let pe = tabela(&mut d, lo[0], y, &[18., 24., 24., 16., 28., 24.], &["Fio", "De", "Para", "Diâm.", "Cor", "Corte"], &fios);
        let x2 = lo[0] + 134. + 10.;
        d.texto(Camada::Cota, [x2, y + 2.5], 2.8, "Lista de material");
        let linhas: Vec<Vec<String>> = material.into_iter().map(|(q, t)| vec![q, t]).collect();
        let pe2 = tabela(&mut d, x2, y, &[22., 78.], &["Qtd", "Descrição"], &linhas);
        let mut yn = pe.min(pe2) - 6.;
        let mut notas = vec![
            format!("Comprimentos em mm, reais. O corte de cada fio soma {} mm de sobra em cada ponta.", num(self.sobra)),
            format!("Diâmetro do feixe estimado com ocupação de {}, sem norma.", num(self.ocupacao)),
        ];
        notas.extend(self.avisos().into_iter().map(|a| format!("Atenção: {a}.")));
        if !livres {
            notas.push("Prancha apertada nesta escala: algum texto pode encostar em linha.".into());
        }
        for t in notas {
            d.texto(Camada::Cota, [lo[0], yn], 2.5, t);
            yn -= 4.5;
        }
        Ok(d)
    }
}

/// Menor distância entre dois segmentos no plano (0 se cruzam).
fn distancia(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> f64 {
    let lado = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    if lado(a, b, c) * lado(a, b, d) < 0. && lado(c, d, a) * lado(c, d, b) < 0. {
        return 0.;
    }
    let ate = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| {
        let v = [q[0] - p[0], q[1] - p[1]];
        let t = (((r[0] - p[0]) * v[0] + (r[1] - p[1]) * v[1]) / (v[0] * v[0] + v[1] * v[1]).max(1e-18)).clamp(0., 1.);
        (p[0] + v[0] * t - r[0]).hypot(p[1] + v[1] * t - r[1])
    };
    ate(a, b, c).min(ate(a, b, d)).min(ate(c, d, a)).min(ate(c, d, b))
}

/// Chicotes guardados na peça.
pub fn chicotes(doc: &Document) -> Vec<Chicote> {
    doc.props.custom.iter().find(|(k, _)| k == CHAVE).and_then(|(_, v)| serde_json::from_str(v).ok()).unwrap_or_default()
}

/// Guarda os chicotes; a lista vazia apaga a propriedade.
pub fn gravar(doc: &mut Document, v: &[Chicote]) -> Result<(), String> {
    let texto = serde_json::to_string(v).map_err(|e| e.to_string())?;
    doc.props.custom.retain(|(k, _)| k != CHAVE);
    if !v.is_empty() {
        doc.props.custom.push((CHAVE.into(), texto));
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::folha_rotulos::encostados;

    /// Exemplo à mão: A–D1 300; D1–B 300; D1–C dobra 90° com raio 20: (100 − 20) + (150 − 20) + 20·π/2
    /// = 241,4159. Fios com 25 de sobra em cada ponta: F1 = 600 + 50; F2 e F3 = 541,4159 + 50.
    /// Feixes: A–D1 √((4 + 2,25 + 2,25)/0,7) = 3,4847; D1–B 2; D1–C 1,5 + 1,5 = 3.
    #[test]
    fn comprimentos_e_feixes_batem_com_a_conta() {
        let c = Chicote::exemplo();
        let f = c.feixes().unwrap();
        for (x, (l, d)) in f.iter().zip([(300., 3.484_660), (300., 2.), (241.415_927, 3.)]) {
            assert!((x.comprimento - l).abs() < 1e-5 && (x.diametro - d).abs() < 1e-5, "{x:?}");
        }
        let v = c.caminhos().unwrap();
        for (x, l) in v.iter().zip([650., 591.415_927, 591.415_927]) {
            assert!((x.comprimento - l).abs() < 1e-5, "{x:?}");
        }
        assert_eq!(v[1].trechos, vec![0, 2]);
        assert!(c.avisos().is_empty(), "{:?}", c.avisos());
        // material: 2 · 591,4159 de fio de 1,5, mas de cores diferentes, ficam em linhas separadas
        assert_eq!(c.material().unwrap().len(), 3 + 3);
    }

    #[test]
    fn prancha_guarda_o_comprimento_de_cada_trecho_e_a_escala() {
        let mut c = Chicote::exemplo();
        // mais ramais, para obrigar a escolher ângulo
        for (k, y) in [(0usize, 80.), (1, 60.), (1, 90.), (3, 70.)] {
            c.nos.push(No { nome: format!("R{}", c.nos.len()), pos: [c.nos[k].pos[0], c.nos[k].pos[1] + y, c.nos[k].pos[2] + y] });
            c.trechos.push(Trecho { a: k, b: c.nos.len() - 1, ..Default::default() });
        }
        let p = c.achatar().unwrap();
        for (k, t) in c.trechos.iter().enumerate() {
            let l = (p[t.a][0] - p[t.b][0]).hypot(p[t.a][1] - p[t.b][1]);
            assert!((l - c.comprimento(k).unwrap()).abs() < 1e-9, "trecho {k}: {l}");
        }
        for (i, s) in c.trechos.iter().enumerate() {
            for t in &c.trechos[i + 1..] {
                if [t.a, t.b].iter().all(|n| *n != s.a && *n != s.b) {
                    assert!(distancia(p[s.a], p[s.b], p[t.a], p[t.b]) > 0.5, "{s:?} e {t:?}");
                }
            }
        }
        // o desenho em 1:2 tem metade do tamanho e escreve a medida real
        let e = Chicote::exemplo();
        let d = e.prancha(2.).unwrap();
        let eixo = d.tracos.iter().find(|t| t.camada == Camada::Marcacao).unwrap();
        assert!(((eixo.pts[1][0] - eixo.pts[0][0]).hypot(eixo.pts[1][1] - eixo.pts[0][1]) - 150.).abs() < 1e-9);
        assert!(d.rotulos.iter().any(|r| r.texto.starts_with("300.0 ")) && d.rotulos.iter().any(|r| r.texto.contains("escala 1:2")));
        assert!(encostados(&d, 0.2).is_empty(), "{:?}", encostados(&d, 0.2));
    }

    #[test]
    fn malha_no_solto_e_fio_sem_ligacao_dizem_o_motivo() {
        let mut c = Chicote::exemplo();
        c.trechos.push(Trecho { a: 0, b: 3, ..Default::default() });
        assert!(c.achatar().unwrap_err().contains("fecha uma volta"));
        let mut c = Chicote::exemplo();
        c.nos.push(No { nome: "Z".into(), pos: [0., 0., 9.] });
        assert!(c.achatar().unwrap_err().contains("«Z»"));
        let mut c = Chicote::exemplo();
        c.trechos.remove(2);
        assert!(c.caminhos().unwrap_err().contains("F2"));
        assert_eq!(c.avisos().len(), 1);
        let mut c = Chicote::exemplo();
        c.trechos[2].raio = 200.;
        assert!(c.feixes().unwrap_err().contains("reduza o raio"));
    }

    #[test]
    fn avisos_de_pino_e_de_raio() {
        let mut c = Chicote::exemplo();
        c.fios[1].de.1 = 1;
        c.fios[2].para.1 = 9;
        c.raio_min_x = 10.;
        let a = c.avisos();
        // pino 1 repetido, pino 9 que não existe e raio 20 < 10 · 3
        assert_eq!(a.len(), 3, "{a:?}");
    }

    #[test]
    fn lista_de_fios_vai_e_volta() {
        let c = Chicote::exemplo();
        assert_eq!(Chicote::fios_de_csv(&c.csv().unwrap()).unwrap(), c.fios);
        assert_eq!(Chicote::fios_de_csv("F9;X1;1;X2;2;1,5").unwrap()[0].diametro, 1.5);
        assert!(Chicote::fios_de_csv("fio;a\nF1;X1;um;X2;1;2;preto").unwrap_err().starts_with("linha 2"));
        assert!(Chicote::fios_de_csv("").is_err());
        let mut r = c.clone();
        r.fios[0].cor = "a;b".into();
        assert!(r.csv().is_err());
    }

    #[test]
    fn salvar_reabrir_e_apagar() {
        let mut d = Document::new("t");
        let antes = d.clone();
        gravar(&mut d, &[Chicote::exemplo()]).unwrap();
        let volta = Document::from_json(&d.to_json()).unwrap();
        assert_eq!(chicotes(&volta), vec![Chicote::exemplo()]);
        gravar(&mut d, &[]).unwrap();
        assert_eq!(d, antes);
        assert_eq!(Chicote::exemplo().linhas().len(), 3);
    }
}
