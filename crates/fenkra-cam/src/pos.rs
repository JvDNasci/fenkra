// SPDX-License-Identifier: LGPL-2.1-or-later
//! Pós-processador: caminhos viram G-code comum em mm (G0, G1, G2, G3, G4, G17, G21, G90, S, M3, M5).
//!
//! O arquivo só tem ASCII, com ponto decimal, em qualquer idioma do sistema. O aviso de simular sem
//! material sai sempre: se o modelo do cabeçalho não tiver `{aviso}`, ele entra na primeira linha.

use crate::geo::{self, P3};
use crate::operacoes::Mov;
use crate::preparo::Montado;
use fenkra_core::cam::{Maquina, Operacao, Pos, TipoFerramenta, Troca};

/// Aviso gravado em todo programa.
pub const AVISO: [&str; 2] = ["SIMULE NA MAQUINA, SEM MATERIAL, ANTES DE CORTAR", "CONFIRA ZERO DA PECA, FERRAMENTAS E FIXACAO"];

pub struct Bloco<'a> {
    pub op: &'a Operacao,
    pub movs: &'a [Mov],
}

/// Programa escrito: o texto e a operação de cada linha.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Escrito {
    pub texto: String,
    pub op_da_linha: Vec<Option<u32>>,
}

/// Número com ponto decimal, sem zeros à direita e sem "-0".
pub fn numero(v: f64, casas: usize) -> String {
    let mut s = format!("{v:.casas$}");
    if s.contains('.') {
        s.truncate(s.trim_end_matches('0').trim_end_matches('.').len());
    }
    if s == "-0" { "0".into() } else { s }
}

/// Texto que qualquer controle aceita num comentário.
pub fn ascii(t: &str) -> String {
    t.chars().filter_map(|c| Some(match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'A',
        'É' | 'È' | 'Ê' | 'Ë' => 'E',
        'Í' | 'Ì' | 'Î' | 'Ï' => 'I',
        'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'O',
        'Ú' | 'Ù' | 'Û' | 'Ü' => 'U',
        'Ç' => 'C',
        '×' => 'x',
        'Ø' | 'ø' => 'D',
        '−' | '–' | '—' => '-',
        // parêntese ou ponto e vírgula dentro do comentário o fecharia ou abriria outro
        '(' | ')' | ';' | '%' => ' ',
        c if c.is_ascii() && !c.is_ascii_control() => c,
        _ => return None,
    })).take(60).collect::<String>().trim().to_string()
}

struct Escritor<'a> {
    pos: &'a Pos,
    linhas: Vec<(String, Option<u32>)>,
    /// últimos X, Y, Z e F escritos
    ultimo: [String; 4],
    xyz: P3,
}

impl Escritor<'_> {
    fn l(&mut self, t: impl Into<String>, op: Option<u32>) {
        self.linhas.push((t.into(), op));
    }
    fn comentario(&self, t: &str) -> String {
        if self.pos.parenteses { format!("({})", ascii(t)) } else { format!(";{}", ascii(t)) }
    }
    fn n(&self, v: f64) -> String {
        numero(v, self.pos.casas.clamp(2, 6))
    }
    /// Palavras X, Y e Z que mudaram; `sempre` repete X e Y.
    fn eixos(&mut self, p: P3, sempre: bool) -> String {
        let mut s = String::new();
        for i in 0..3 {
            if p[i].is_nan() {
                continue;
            }
            let t = self.n(p[i]);
            if t != self.ultimo[i] || (sempre && i < 2) {
                s.push_str(&format!(" {}{t}", ['X', 'Y', 'Z'][i]));
                self.ultimo[i] = t;
            }
            self.xyz[i] = p[i];
        }
        s
    }
    fn f(&mut self, f: f64) -> String {
        let t = numero(f, 1);
        if t == self.ultimo[3] {
            return String::new();
        }
        self.ultimo[3].clone_from(&t);
        format!(" F{t}")
    }
    fn esquecer(&mut self) {
        self.ultimo = Default::default();
        self.xyz = [f64::NAN; 3];
    }
    fn mov(&mut self, m: &Mov, op: &Operacao) {
        let id = Some(op.id);
        match *m {
            Mov::Rapido(p) => {
                let e = self.eixos(p, false);
                if !e.is_empty() {
                    self.l(format!("G0{e}"), id);
                }
            }
            Mov::Reta { p, f } => {
                let e = self.eixos(p, false);
                if !e.is_empty() {
                    let f = self.f(f);
                    self.l(format!("G1{e}{f}"), id);
                }
            }
            Mov::Arco { p, centro, horario, f } => {
                let de = self.xyz;
                if !self.pos.arcos {
                    let pts = geo::pontos_do_arco([de[0], de[1]], [p[0], p[1]], centro, horario, 0.002);
                    let n = pts.len() as f64;
                    for (k, q) in pts.iter().enumerate() {
                        let z = de[2] + (p[2] - de[2]) * (k + 1) as f64 / n;
                        self.mov(&Mov::Reta { p: [q[0], q[1], z], f }, op);
                    }
                    return;
                }
                // o centro é medido do ponto como ele foi escrito
                let v = |s: &str| s.parse::<f64>().unwrap_or(0.);
                let (x0, y0) = (v(&self.ultimo[0]), v(&self.ultimo[1]));
                let e = self.eixos(p, true);
                let f = self.f(f);
                let (i, j) = (self.n(centro[0] - x0), self.n(centro[1] - y0));
                self.l(format!("G{}{e} I{i} J{j}{f}", if horario { 2 } else { 3 }), id);
            }
            Mov::Pausa(s) => {
                if s > 0. {
                    let p = if self.pos.pausa_ms { numero(s * 1000., 0) } else { numero(s, 2) };
                    self.l(format!("G4 P{p}"), id);
                }
            }
            Mov::Liga => {
                let s = numero(op.corte.rpm, 0);
                self.l(format!("M3 S{s}"), id);
            }
            Mov::Desliga => self.l("M5", id),
        }
    }
}

pub fn escrever(nome: &str, pos: &Pos, maq: &Maquina, m: &Montado, blocos: &[Bloco]) -> Escrito {
    let mut w = Escritor { pos, linhas: vec![], ultimo: Default::default(), xyz: [f64::NAN; 3] };
    let aviso: Vec<String> = AVISO.iter().map(|a| w.comentario(a)).collect();
    let mut usadas: Vec<&Operacao> = vec![];
    for b in blocos {
        if !usadas.iter().any(|o| o.ferramenta == b.op.ferramenta) {
            usadas.push(b.op);
        }
    }
    let t = m.bloco.tamanho();
    let bloco = w.comentario(&format!("BLOCO X{} Y{} Z{}  TOPO EM Z{}", w.n(t[0]), w.n(t[1]), w.n(t[2]), w.n(m.bloco.max[2])));
    let ferramentas: Vec<String> = usadas.iter().map(|o| w.comentario(&format!("T{} D{} {}", o.ferramenta.numero, w.n(o.ferramenta.diametro), o.ferramenta.nome))).collect();
    let preencher = |modelo: &str| {
        modelo
            .replace("{programa}", &ascii(nome))
            .replace("{maquina}", &ascii(&maq.nome))
            .replace("{aviso}", &aviso.join("\n"))
            .replace("{bloco}", &bloco)
            .replace("{ferramentas}", &ferramentas.join("\n"))
            .replace("{z_seguro}", &w.n(m.z_seguro))
    };
    let (cabecalho, rodape) = (preencher(&pos.cabecalho), preencher(&pos.rodape));
    if !pos.cabecalho.contains("{aviso}") {
        for a in &aviso {
            w.l(a.clone(), None);
        }
    }
    let modelo = |w: &mut Escritor, t: &str| t.lines().map(str::trim).filter(|l| !l.is_empty()).for_each(|l| w.l(l, None));
    modelo(&mut w, &cabecalho);
    let mut na_maquina: Option<&Operacao> = None;
    for b in blocos {
        let (o, f) = (b.op, &b.op.ferramenta);
        let id = Some(o.id);
        let feixe = f.tipo == TipoFerramenta::Feixe;
        let t = w.comentario(&format!("OP {} {} T{}", o.id, o.nome, f.numero));
        w.l(t, id);
        let mesma = na_maquina.is_some_and(|x| x.ferramenta == *f);
        if !mesma && !feixe {
            if na_maquina.is_some() {
                w.l("M5", id);
            }
            match pos.troca {
                Troca::Trocador => {
                    w.l(format!("T{} M6", f.numero), id);
                    w.l(format!("G43 H{}", f.numero), id);
                }
                Troca::Manual if na_maquina.is_some() => {
                    let t = w.comentario(&format!("COLOQUE T{} {} E REFACA O ZERO EM Z", f.numero, f.nome));
                    w.l(t, id);
                    w.l("M0", id);
                }
                Troca::Manual => {}
            }
            w.esquecer();
        }
        if !feixe && !(mesma && na_maquina.is_some_and(|x| x.corte.rpm == o.corte.rpm)) {
            w.l(format!("M3 S{}", numero(o.corte.rpm, 0)), id);
            w.mov(&Mov::Pausa(pos.espera_fuso), o);
        }
        na_maquina = Some(o);
        // toda operação começa dizendo a altura, mesmo que seja a de antes
        w.ultimo[2].clear();
        for m in b.movs {
            w.mov(m, o);
        }
    }
    w.l("M5", None);
    modelo(&mut w, &rodape);
    let mut e = Escrito::default();
    for (k, (t, op)) in w.linhas.iter().enumerate() {
        if pos.numerar && !t.starts_with(['(', ';', '%']) {
            e.texto.push_str(&format!("N{} ", 10 * (k + 1)));
        }
        e.texto.push_str(t);
        e.texto.push('\n');
        e.op_da_linha.push(*op);
    }
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeros_com_ponto_e_sem_sobra() {
        assert_eq!(numero(1.5, 3), "1.5");
        assert_eq!(numero(-0.0001, 3), "0");
        assert_eq!(numero(10., 3), "10");
        assert_eq!(numero(1234567.891, 3), "1234567.891");
        assert_eq!(numero(100., 0), "100", "zero à esquerda do ponto não some");
    }

    #[test]
    fn comentario_so_com_ascii() {
        assert_eq!(ascii("Bolsão (Ø6) × 2; fim"), "Bolsao  D6  x 2  fim");
    }
}
