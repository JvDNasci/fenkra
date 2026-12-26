// SPDX-License-Identifier: LGPL-2.1-or-later
//! Conferência da fileira (B621, ADR 0151): ponta ou cabeça batendo em outra peça e espaço para a
//! ferramenta. Só avisa. Cada verificação é um cilindro interceptado com as peças de perto; por isso ela é
//! ligada pela pessoa, e a caixa envolvente descarta o que está longe antes de chamar o kernel.

use super::*;

/// Afastamento da superfície: o cilindro não pode contar a chapa em que se apoia (mm).
const SOLTO: f64 = 0.2;
/// Volume comum abaixo disto é encosto, não colisão (mm³).
const ENCOSTO: f64 = 0.05;

/// Ferramenta já com as medidas resolvidas.
pub(super) struct Ferramenta {
    pub d: f64,
    pub h: f64,
    pub cabeca: bool,
    pub ponta: bool,
}

/// O que sobra do prendedor de cada lado da pilha: raio e altura.
#[derive(Clone, Copy)]
pub(super) struct Sobras {
    pub cabeca: Option<(f64, f64)>,
    pub ponta: Option<(f64, f64)>,
}

pub(super) struct Conferido {
    pub ch: (u16, u16),
    /// apoio da cabeça, sentido e pega
    pub p: V3,
    pub dir: V3,
    pub pega: f64,
    /// quanto a chapa curva sobe dentro do raio pedido, para o lado da cabeça e da ponta, por mm² de raio
    pub curva: [f64; 2],
    pub sobras: Sobras,
}

/// Subida da face em volta de `q`, para fora e para dentro do material, dividida pelo raio ao quadrado:
/// num cilindro de raio R é 1/2R do lado côncavo e zero do outro.
pub(super) fn curvatura(f: &Face, q: V3, n: V3) -> [f64; 2] {
    const R: f64 = 2.;
    let base = if n[0].abs() < 0.8 { [1., 0., 0.] } else { [0., 1., 0.] };
    let a = unit(cross(n, base));
    let b = cross(n, a);
    let mut v = [0f64; 2];
    for e in [a, b, a.map(|x| -x), b.map(|x| -x)] {
        if let Ok((p, _)) = f.perto(soma(q, e, R)) {
            let sobe = dot(sub(p, q), n) / (R * R);
            v = [v[0].max(sobe), v[1].max(-sobe)];
        }
    }
    v
}

fn bate(mt: &Material, o: V3, u: V3, r: f64, h: f64) -> Result<bool, String> {
    let (p, d) = (mt.para_ela.point(o), unit(mt.para_ela.dir(u)));
    for k in 0..3 {
        let (meio, meia) = (p[k] + d[k] * h / 2., d[k].abs() * h / 2. + r * (1. - d[k] * d[k]).max(0.).sqrt());
        if meio + meia < mt.caixa.0[k] || meio - meia > mt.caixa.1[k] {
            return Ok(false);
        }
    }
    let cil = Shape::hole_tool(p, d, 2. * r, h, fenkra_kernel::HoleShape::Simple).map_err(|e| e.0)?;
    Ok(mt.forma.comum_medida(&cil).map_err(|e| e.0)?.mass().volume > ENCOSTO)
}

/// Junta por peça e lado, na ordem em que aparece.
#[derive(Default)]
struct Achados(Vec<((Id, bool), Vec<(u16, u16)>)>);

impl Achados {
    fn ver(&mut self, comp: Id, na_ponta: bool, ch: (u16, u16)) {
        match self.0.iter_mut().find(|x| x.0 == (comp, na_ponta)) {
            Some(x) => x.1.push(ch),
            None => self.0.push(((comp, na_ponta), vec![ch])),
        }
    }
}

pub(super) fn conferir(v: &[Conferido], mats: &[Material], ferramenta: &Ferramenta, avisos: &mut Vec<Aviso>) {
    let (mut corpo, mut acesso) = (Achados::default(), Achados::default());
    let mut falhas: Vec<(u16, u16)> = vec![];
    for x in v {
        let lados = [(false, x.p, x.dir.map(|k| -k), x.curva[0], x.sobras.cabeca, ferramenta.cabeca), (true, soma(x.p, x.dir, x.pega), x.dir, x.curva[1], x.sobras.ponta, ferramenta.ponta)];
        for (na_ponta, o, u, curva, sobra, com_ferramenta) in lados {
            let pedidos = [(sobra, true), (com_ferramenta.then_some((ferramenta.d / 2., ferramenta.h)), false)];
            for (r, h, e_corpo) in pedidos.into_iter().filter_map(|(m, c)| m.map(|(r, h)| (r, h, c))) {
                let base = SOLTO + 1.1 * curva * r * r;
                if h <= base || r <= 0. {
                    continue;
                }
                for mt in mats {
                    match bate(mt, soma(o, u, base), u, r, h - base) {
                        Ok(true) if e_corpo => corpo.ver(mt.comp, na_ponta, x.ch),
                        Ok(true) => acesso.ver(mt.comp, na_ponta, x.ch),
                        Ok(false) => {}
                        Err(_) if falhas.contains(&x.ch) => {}
                        Err(_) => falhas.push(x.ch),
                    }
                }
            }
        }
    }
    let nome = |c: Id| mats.iter().find(|m| m.comp == c).map_or("", |m| m.nome.as_str());
    let lado = |na_ponta: bool| if na_ponta { "do lado da ponta" } else { "do lado da cabeça" };
    for ((c, na_ponta), pontos) in corpo.0 {
        avisos.push(Aviso { erro: true, texto: format!("{}: {} batendo nesta peça {}", nome(c), conta(pontos.len()), lado(na_ponta)), pontos });
    }
    for ((c, na_ponta), pontos) in acesso.0 {
        avisos.push(Aviso { erro: true, texto: format!("{}: {} sem espaço para a ferramenta {}", nome(c), conta(pontos.len()), lado(na_ponta)), pontos });
    }
    if !falhas.is_empty() {
        avisos.push(Aviso { erro: true, texto: format!("{} sem conferência de colisão: o cálculo falhou", conta(falhas.len())), pontos: falhas });
    }
}
