// SPDX-License-Identifier: LGPL-2.1-or-later
//! PLT (B600): a linguagem de pena das plotters e das máquinas de recorte. Cada comando tem duas letras
//! e a unidade é fixa, de 0,025 mm. Reta, arco e círculo entram e saem; a pena vira camada.
//!
//! A grade da pena arredonda tudo a 0,025 mm. O fim de um arco, que o arquivo só dá pelo ângulo, cai
//! entre dois pontos dela: a gravação encosta a pena no ponto certo com um traço de até um passo e meio,
//! e a leitura junta esse traço ao arco em vez de criar uma linha minúscula.

use crate::ErroConv;
use fenkra_dxf::{arco_do_bojo, Camada, Desenho, Entidade, Item, Unidade};
use std::collections::BTreeMap;
use std::fmt::Write as _;

type P2 = [f64; 2];

/// Milímetros por passo da pena.
const PASSO: f64 = 0.025;
/// Maior coordenada aceita, em passos: 25 km. Acima disso o número é lixo.
const MAIOR: f64 = 1e9;
/// Traço até aqui, em passos, logo depois de um arco, é o acerto do fim dele.
const ACERTO: f64 = 1.5;
/// Trechos por vão de curva na gravação.
const TRECHOS: usize = 16;

/// Comandos que desenham ou movem a pena.
const DESENHA: [&str; 11] = ["PU", "PD", "PA", "PR", "AA", "AR", "CI", "EA", "ER", "RA", "RR"];
/// Comandos de preparo, que não mudam a geometria.
const PREPARO: [&str; 26] = ["IN", "DF", "BP", "PS", "SP", "NP", "VS", "FS", "AS", "PW", "PC", "WU", "LT", "LA", "UL", "CO", "PG", "EC", "NR", "CT", "QL", "MC", "PP", "TR", "SD", "AC"];

fn ruim(m: impl std::fmt::Display) -> ErroConv {
    ErroConv::Leitura(format!("PLT: {m}"))
}

struct Comando<'a> {
    nome: String,
    corpo: &'a [u8],
    /// o arquivo acabou no meio deste comando
    cortado: bool,
}

/// Separa os comandos. As sequências de escape preparam a máquina e ficam de fora.
struct Comandos<'a> {
    b: &'a [u8],
    i: usize,
    /// byte que fecha um texto; o comando DT troca
    fim_do_texto: u8,
}

impl<'a> Comandos<'a> {
    fn escape(&mut self) {
        self.i += 1;
        match self.b.get(self.i) {
            // `ESC . letra parâmetros :`; sem parâmetro não há os dois pontos
            Some(b'.') => {
                self.i += 2;
                let inicio = self.i;
                while self.b.get(self.i).is_some_and(|c| c.is_ascii_digit() || *c == b';') {
                    self.i += 1;
                }
                if self.b.get(self.i) == Some(&b':') {
                    self.i += 1;
                } else {
                    self.i = inicio;
                }
            }
            // `ESC % 0 B`, `ESC & l 1 X`: vai até a letra maiúscula
            Some(b'%' | b'&' | b'*' | b'(' | b')') => {
                while self.b.get(self.i).is_some_and(|c| !c.is_ascii_uppercase()) {
                    self.i += 1;
                }
                self.i += 1;
            }
            _ => self.i += 1,
        }
    }

    fn proximo(&mut self) -> Result<Option<Comando<'a>>, ErroConv> {
        loop {
            match self.b.get(self.i) {
                None => return Ok(None),
                Some(0x1b) => self.escape(),
                Some(c) if c.is_ascii_alphabetic() => break,
                Some(c) if c.is_ascii_whitespace() || matches!(c, b';' | b',' | 0 | 3) => self.i += 1,
                Some(_) => return Err(ruim(format!("conteúdo inesperado no byte {}: o arquivo está corrompido", self.i))),
            }
        }
        let Some(letras) = self.b.get(self.i..self.i + 2).filter(|l| l.iter().all(u8::is_ascii_alphabetic)) else {
            return Err(ruim(format!("comando incompleto no byte {}: o arquivo está cortado ou corrompido", self.i)));
        };
        let nome = String::from_utf8_lossy(letras).to_uppercase();
        self.i += 2;
        let inicio = self.i;
        let acabou = |c: u8| match nome.as_str() {
            "LB" => c == self.fim_do_texto,
            // a codificação compacta usa letras: só o ponto e vírgula fecha
            "PE" | "CO" => c == b';',
            _ => c == b';' || c.is_ascii_alphabetic() || c == 0x1b,
        };
        if nome == "DT" {
            if let Some(c) = self.b.get(self.i).filter(|c| **c != b';') {
                self.fim_do_texto = *c;
                self.i += 1;
            }
            return Ok(Some(Comando { nome, corpo: &[], cortado: false }));
        }
        while self.b.get(self.i).is_some_and(|c| !acabou(*c)) {
            self.i += 1;
        }
        let corpo = &self.b[inicio..self.i];
        // número colado no fim do arquivo pode ter perdido algarismos
        let cortado = self.i >= self.b.len() && corpo.last().is_some_and(|c| !c.is_ascii_whitespace());
        if self.b.get(self.i).is_some_and(|c| *c == b';' || nome == "LB") {
            self.i += 1;
        }
        Ok(Some(Comando { nome, corpo, cortado }))
    }
}

fn numeros(c: &Comando) -> Result<Vec<f64>, ErroConv> {
    let t = String::from_utf8_lossy(c.corpo);
    let mut v = Vec::new();
    for w in t.split(|c: char| c == ',' || c.is_whitespace()).filter(|w| !w.is_empty()) {
        // o sinal também separa: `100-50`
        let mut inicio = 0;
        for (i, k) in w.char_indices().chain([(w.len(), '-')]) {
            if i > inicio && matches!(k, '-' | '+') {
                let n: f64 = w[inicio..i].parse().map_err(|_| ruim(format!("número inválido em {}: '{}'", c.nome, &w[inicio..i])))?;
                if !n.is_finite() || n.abs() > MAIOR {
                    return Err(ruim(format!("número fora da faixa em {}", c.nome)));
                }
                v.push(n);
                inicio = i;
            }
        }
    }
    Ok(v)
}

/// Os primeiros comandos são todos de plotter? A assinatura é fraca, então isto é o último teste.
pub(crate) fn parece(b: &[u8]) -> bool {
    let b = &b[..b.len().min(4096)];
    if !b.contains(&b';') {
        return false;
    }
    let mut c = Comandos { b, i: 0, fim_do_texto: 3 };
    let mut n = 0;
    while n < 3 {
        match c.proximo() {
            Ok(Some(k)) if DESENHA.contains(&k.nome.as_str()) || PREPARO.contains(&k.nome.as_str()) || matches!(k.nome.as_str(), "IP" | "SC" | "RO" | "IW") => {
                if numeros(&k).is_err() {
                    return false;
                }
                n += 1;
            }
            Ok(None) => return n >= 2,
            _ => return false,
        }
    }
    true
}

struct Leitor {
    pos: P2,
    baixa: bool,
    relativo: bool,
    pena: i64,
    itens: Vec<Item>,
    /// o último item é um arco aberto que termina na posição da pena
    depois_de_arco: Option<(P2, f64)>,
}

impl Leitor {
    fn por(&mut self, e: Entidade) {
        self.itens.push(Item::novo(&format!("Pena {}", self.pena), e));
    }

    fn mover(&mut self, p: P2) {
        let passo = (p[0] - self.pos[0]).hypot(p[1] - self.pos[1]);
        let arco = self.depois_de_arco.take();
        if self.baixa && passo > 0. {
            match arco {
                Some((inicio, bojo)) if passo <= ACERTO => {
                    self.itens.pop();
                    self.arco(inicio, p, bojo);
                }
                _ => self.por(Entidade::Linha(mm(self.pos), mm(p))),
            }
        }
        self.pos = p;
    }

    fn arco(&mut self, a: P2, b: P2, bojo: f64) {
        let (a, b) = (mm(a), mm(b));
        let e = match arco_do_bojo(a, b, bojo) {
            Some((centro, raio, anti)) => {
                let angulo = |p: P2| (p[1] - centro[1]).atan2(p[0] - centro[0]).to_degrees();
                let (ini, fim) = if anti { (angulo(a), angulo(b)) } else { (angulo(b), angulo(a)) };
                Entidade::Arco { centro, raio, ini, fim }
            }
            None => Entidade::Linha(a, b),
        };
        self.por(e);
    }

    /// Arco a partir da posição da pena, em volta de `c`.
    fn girar(&mut self, c: P2, graus: f64) {
        let (dx, dy) = (self.pos[0] - c[0], self.pos[1] - c[1]);
        let raio = dx.hypot(dy);
        self.depois_de_arco = None;
        if raio < 1e-9 || graus == 0. {
            return;
        }
        if graus.abs() >= 360. - 1e-9 {
            if self.baixa {
                self.por(Entidade::Circulo { centro: mm(c), raio: raio * PASSO });
            }
            return;
        }
        let (s, k) = graus.to_radians().sin_cos();
        let fim = [c[0] + dx * k - dy * s, c[1] + dx * s + dy * k];
        let (inicio, bojo) = (self.pos, (graus.to_radians() / 4.).tan());
        if self.baixa {
            self.arco(inicio, fim, bojo);
            self.depois_de_arco = Some((inicio, bojo));
        }
        self.pos = fim;
    }

    fn retangulo(&mut self, q: P2) {
        let p = self.pos;
        let cantos = [p, [q[0], p[1]], q, [p[0], q[1]]];
        for i in 0..4 {
            let (a, b) = (cantos[i], cantos[(i + 1) % 4]);
            if a != b {
                self.por(Entidade::Linha(mm(a), mm(b)));
            }
        }
    }
}

fn mm(p: P2) -> P2 {
    p.map(|v| v * PASSO)
}

pub(crate) fn ler(b: &[u8]) -> Result<Desenho, ErroConv> {
    let mut c = Comandos { b, i: 0, fim_do_texto: 3 };
    let mut l = Leitor { pos: [0.; 2], baixa: false, relativo: false, pena: 1, itens: vec![], depois_de_arco: None };
    let mut ignorados: BTreeMap<String, usize> = BTreeMap::new();
    while let Some(k) = c.proximo()? {
        let nome = k.nome.as_str();
        if !DESENHA.contains(&nome) && !matches!(nome, "SP" | "SC" | "IN" | "DF") {
            if !PREPARO.contains(&nome) && !matches!(nome, "IP" | "IW" | "RO" | "DT" | "PM") {
                *ignorados.entry(k.nome.clone()).or_default() += 1;
            }
            continue;
        }
        if k.cortado && DESENHA.contains(&nome) {
            return Err(ruim("o arquivo acaba no meio de um comando: ele está cortado"));
        }
        let v = numeros(&k)?;
        let pede = |n: usize| if v.len() >= n { Ok(()) } else { Err(ruim(format!("o comando {nome} pede {n} números e tem {}", v.len()))) };
        let absoluto = |l: &Leitor, x: f64, y: f64, relativo: bool| if relativo { [l.pos[0] + x, l.pos[1] + y] } else { [x, y] };
        match nome {
            "IN" | "DF" => {
                (l.relativo, l.depois_de_arco) = (false, None);
                if nome == "IN" {
                    (l.baixa, l.pos) = (false, [0.; 2]);
                }
            }
            "SP" => l.pena = v.first().map(|n| *n as i64).filter(|n| *n > 0).unwrap_or(1),
            "SC" if !v.is_empty() => return Err(ruim("o arquivo usa escala própria (comando SC), que depende do papel da máquina: grave em unidades da plotter ou em DXF")),
            "SC" => {}
            "PU" | "PD" | "PA" | "PR" => {
                match nome {
                    "PU" => l.baixa = false,
                    "PD" => l.baixa = true,
                    "PA" => l.relativo = false,
                    _ => l.relativo = true,
                }
                if v.len() % 2 != 0 {
                    return Err(ruim(format!("o comando {nome} tem coordenadas em número ímpar: o arquivo está cortado ou corrompido")));
                }
                for q in v.chunks_exact(2) {
                    let p = absoluto(&l, q[0], q[1], l.relativo);
                    l.mover(p);
                }
            }
            "AA" | "AR" => {
                pede(3)?;
                let centro = absoluto(&l, v[0], v[1], nome == "AR");
                l.girar(centro, v[2]);
            }
            "CI" => {
                pede(1)?;
                if v[0] == 0. {
                    return Err(ruim("círculo de raio zero"));
                }
                let centro = mm(l.pos);
                l.por(Entidade::Circulo { centro, raio: v[0].abs() * PASSO });
            }
            // EA, ER e os cheios RA e RR, que entram pelo contorno
            _ => {
                pede(2)?;
                let q = absoluto(&l, v[0], v[1], nome.ends_with('R'));
                l.retangulo(q);
            }
        }
    }
    let mut camadas: Vec<Camada> = Vec::new();
    for i in &l.itens {
        if !camadas.iter().any(|c| c.nome == i.camada) {
            camadas.push(Camada::nova(&i.camada, 7, "Continuous"));
        }
    }
    Ok(Desenho { unidade: Unidade::Milimetro, camadas, itens: l.itens, ignorados, ..Default::default() })
}

fn passos(p: P2) -> [i64; 2] {
    p.map(|v| (v / PASSO).round() as i64)
}

struct Pena {
    s: String,
    pos: Option<[i64; 2]>,
}

impl Pena {
    fn ir(&mut self, p: [i64; 2]) {
        if self.pos != Some(p) {
            let _ = writeln!(self.s, "PU{},{};", p[0], p[1]);
            self.pos = Some(p);
        }
    }

    fn riscar(&mut self, p: [i64; 2]) {
        if self.pos != Some(p) {
            let _ = writeln!(self.s, "PD{},{};", p[0], p[1]);
            self.pos = Some(p);
        }
    }

    fn linha(&mut self, pontos: impl IntoIterator<Item = P2>) {
        for (i, p) in pontos.into_iter().enumerate() {
            if i == 0 {
                self.ir(passos(p));
            } else {
                self.riscar(passos(p));
            }
        }
    }

    fn arco(&mut self, centro: P2, raio: f64, ini: f64, fim: f64) {
        let ponta = |g: f64| passos([centro[0] + raio * g.to_radians().cos(), centro[1] + raio * g.to_radians().sin()]);
        let (a, b, c) = (ponta(ini), ponta(fim), passos(centro));
        self.ir(a);
        let vao = (fim - ini).rem_euclid(360.);
        if a == b && vao < 180. {
            return;
        }
        // o ângulo sai dos pontos já arredondados, para a pena parar junto do fim
        let angulo = |p: [i64; 2]| ((p[1] - c[1]) as f64).atan2((p[0] - c[0]) as f64).to_degrees();
        let mut graus = (angulo(b) - angulo(a)).rem_euclid(360.);
        if graus == 0. {
            graus = 360.;
        }
        // arco menor do que a grade alcança pode virar do avesso: vale a corda
        if (graus - vao).abs() > 90. {
            self.riscar(b);
            return;
        }
        let _ = writeln!(self.s, "PD;AA{},{},{graus:.6};", c[0], c[1]);
        self.pos = None;
        let _ = writeln!(self.s, "PD{},{};", b[0], b[1]);
        self.pos = Some(b);
    }
}

fn catmull(p: &[P2]) -> Vec<P2> {
    let n = p.len();
    let mut v = vec![p[0]];
    for i in 0..n - 1 {
        let q = |k: isize| p[(i as isize + k).clamp(0, n as isize - 1) as usize];
        let (a, b, c, d) = (q(-1), q(0), q(1), q(2));
        for j in 1..=TRECHOS {
            let t = j as f64 / TRECHOS as f64;
            v.push([0, 1].map(|e| 0.5 * (2. * b[e] + (c[e] - a[e]) * t + (2. * a[e] - 5. * b[e] + 4. * c[e] - d[e]) * t * t + (3. * b[e] - a[e] - 3. * c[e] + d[e]) * t * t * t)));
        }
    }
    v
}

/// Cada camada sai numa pena, na ordem em que aparece.
pub(crate) fn gravar(d: &Desenho) -> Result<String, ErroConv> {
    let mut p = Pena { s: String::from("IN;\n"), pos: None };
    let mut penas: Vec<&str> = Vec::new();
    let mut atual = "";
    for (i, item) in d.itens.iter().enumerate() {
        if i == 0 || item.camada != atual {
            atual = &item.camada;
            let n = penas.iter().position(|c| *c == atual).unwrap_or_else(|| {
                penas.push(atual);
                penas.len() - 1
            });
            let _ = writeln!(p.s, "SP{};", n + 1);
        }
        match &item.entidade {
            Entidade::Linha(a, b) => p.linha([*a, *b]),
            Entidade::Circulo { centro, raio } => {
                let r = (raio / PASSO).round() as i64;
                if r == 0 {
                    return Err(ErroConv::Gravacao(format!("PLT: um círculo de raio {raio} mm some na grade de 0,025 mm da pena: grave em DXF ou SVG")));
                }
                p.ir(passos(*centro));
                let _ = writeln!(p.s, "CI{r};");
            }
            Entidade::Arco { centro, raio, ini, fim } => p.arco(*centro, *raio, *ini, *fim),
            Entidade::Polilinha { vertices, fechada } => {
                let n = vertices.len();
                for k in 0..if *fechada { n } else { n.saturating_sub(1) } {
                    let (a, b) = (vertices[k], vertices[(k + 1) % n]);
                    match arco_do_bojo(a.p, b.p, a.bojo) {
                        Some((c, r, anti)) => {
                            let angulo = |q: P2| (q[1] - c[1]).atan2(q[0] - c[0]).to_degrees();
                            let (ini, fim) = if anti { (angulo(a.p), angulo(b.p)) } else { (angulo(b.p), angulo(a.p)) };
                            p.arco(c, r, ini, fim);
                        }
                        None => p.linha([a.p, b.p]),
                    }
                }
            }
            Entidade::Elipse { centro, maior, razao, t0, t1 } => {
                let n = TRECHOS * 8;
                p.linha((0..=n).map(|k| {
                    let (s, c) = (t0 + (t1 - t0) * k as f64 / n as f64).sin_cos();
                    [centro[0] + maior[0] * c - maior[1] * razao * s, centro[1] + maior[1] * c + maior[0] * razao * s]
                }));
            }
            Entidade::Spline { ajuste, .. } if ajuste.len() >= 2 => p.linha(catmull(ajuste)),
            // ponto solto não é contorno, e a pena faria um furo no papel
            _ => {}
        }
    }
    p.s.push_str("PU;\nSP0;\n");
    Ok(p.s)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn retas_relativas_sinal_colado_e_penas() {
        let d = ler(b"\x1b.(IN;SP2;PA0,0;PD400,0PR0,200-400,0;PU;SP1;PA100,100;CI40;SP0;").unwrap();
        // 400 passos são 10 mm
        assert_eq!(d.itens[0].entidade, Entidade::Linha([0., 0.], [10., 0.]));
        assert_eq!(d.itens[1].entidade, Entidade::Linha([10., 0.], [10., 5.]));
        assert_eq!(d.itens[2].entidade, Entidade::Linha([10., 5.], [0., 5.]));
        assert_eq!(d.itens[3].entidade, Entidade::Circulo { centro: [2.5, 2.5], raio: 1. });
        assert_eq!((d.itens[0].camada.as_str(), d.itens[3].camada.as_str()), ("Pena 2", "Pena 1"));
    }

    #[test]
    fn arco_horario_e_anti_horario_e_acerto_do_fim() {
        // de (10, 0) em volta da origem, 90 graus: termina em (0, 10)
        for (graus, y) in [(90i32, 1.), (-90, -1.)] {
            let t = format!("IN;PA400,0;PD;AA0,0,{graus};PD0,{};PU;", 400 * graus.signum());
            let d = ler(t.as_bytes()).unwrap();
            assert_eq!(d.itens.len(), 1, "o acerto não vira linha: {:?}", d.itens);
            let Entidade::Arco { centro, raio, ini, fim } = d.itens[0].entidade else { panic!("{:?}", d.itens) };
            assert!(centro[0].abs() < 1e-9 && centro[1].abs() < 1e-9 && (raio - 10.).abs() < 1e-9);
            let meio = (ini + (fim - ini).rem_euclid(360.) / 2.).to_radians();
            assert!((meio.sin() - y * 0.5f64.sqrt()).abs() < 1e-9, "{ini} {fim}");
        }
    }

    #[test]
    fn texto_nao_vira_comando_e_vai_para_o_relatorio() {
        let d = ler(b"IN;PA0,0;LBPD100,100;\x03PD40,0;").unwrap();
        assert_eq!(d.itens.len(), 1);
        assert_eq!(d.ignorados.get("LB"), Some(&1));
    }

    #[test]
    fn entrada_errada_da_mensagem() {
        for (t, m) in [("IN;SC0,100,0,100;PD10,10;", "escala própria"), ("IN;PD10;", "ímpar"), ("IN;PA0,0;PD10,1", "cortado"), ("IN;AA1,2;", "pede 3"), ("IN;PD1.2.3,4;", "inválido"), ("IN;P", "incompleto"), ("IN;PD9999999999,1;", "faixa")] {
            let e = ler(t.as_bytes()).unwrap_err().to_string();
            assert!(e.contains(m), "{t}: {e}");
        }
    }

    #[test]
    fn so_reconhece_quem_comeca_com_comandos_de_plotter() {
        assert!(parece(b"IN;SP1;PU0,0;PD10,10;"));
        assert!(parece(b"\x1b%-1BBP;IN;SP1;"));
        assert!(!parece(b"isto nao e obj; nem plt"));
        assert!(!parece(b"INFORMACAO; qualquer"));
    }
}
