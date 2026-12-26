// SPDX-License-Identifier: LGPL-2.1-or-later
//! Caminhos das operações 2.5D: faceamento, contorno, bolsão com ilhas e furação, e o contorno do
//! feixe (laser e plasma).
//!
//! Regras de movimento, iguais em todas: rápido só anda em XY na altura segura e só desce até
//! `aproximacao` acima do que já foi cortado; dali em diante é avanço. Fresa que não corta no centro
//! nunca desce reto: entra em rampa ao longo do próprio laço ou em hélice.
//!
//! Sentido: o fuso gira no horário visto de cima, então no corte concordante o material fica à direita
//! de quem anda. Por fora da peça isso é volta horária; dentro de um bolsão, anti-horária.

use crate::geo::{self, Laco, Regiao, Trecho, P2, P3};
use crate::preparo::Montado;
use crate::problema::{Codigo, Problema};
use crate::protecao::Protecao;
use crate::superficie::{self, Queda};
use fenkra_core::cam::{Aneis, AlvoGeo, Entrada, Fundo, Lado, Operacao, TipoFerramenta, TipoOp};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mov {
    Rapido(P3),
    Reta { p: P3, f: f64 },
    Arco { p: P3, centro: P2, horario: bool, f: f64 },
    /// pausa em segundos
    Pausa(f64),
    /// feixe
    Liga,
    Desliga,
}

pub struct Ambiente<'a> {
    pub montado: &'a Montado,
    pub protecao: &'a Protecao,
    /// peça nas coordenadas da máquina, normal para fora
    pub tris: &'a [[P3; 3]],
    pub aproximacao: f64,
    pub tolerancia: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Caminho {
    pub movs: Vec<Mov>,
    pub problemas: Vec<Problema>,
    /// plano deixado por um faceamento: a próxima operação começa nele
    pub topo_novo: Option<f64>,
}

/// Escreve movimentos lembrando onde a ferramenta está.
struct Caneta<'a> {
    movs: Vec<Mov>,
    pos: P3,
    op: &'a Operacao,
    seguro: f64,
    aprox: f64,
}

impl Caneta<'_> {
    fn xy(&self) -> P2 {
        [self.pos[0], self.pos[1]]
    }
    fn subir(&mut self) {
        if self.pos[2] != self.seguro {
            self.pos[2] = self.seguro;
            self.movs.push(Mov::Rapido(self.pos));
        }
    }
    /// Rápido por cima e descida até perto de `z_livre` (altura já sem material).
    fn ir(&mut self, p: P2, z_livre: f64) {
        self.subir();
        self.pos = [p[0], p[1], self.seguro];
        self.movs.push(Mov::Rapido(self.pos));
        let z = (z_livre + self.aprox).min(self.seguro);
        if z < self.seguro {
            self.pos[2] = z;
            self.movs.push(Mov::Rapido(self.pos));
        }
    }
    fn mergulhar(&mut self, z: f64) {
        if (self.pos[2] - z).abs() > 1e-9 {
            self.pos[2] = z;
            self.movs.push(Mov::Reta { p: self.pos, f: self.op.corte.avanco_z });
        }
    }
    fn reta(&mut self, p: P2) {
        if geo::dist(p, self.xy()) > 1e-6 {
            self.pos = [p[0], p[1], self.pos[2]];
            self.movs.push(Mov::Reta { p: self.pos, f: self.op.corte.avanco });
        }
    }
    /// Segue uma linha no espaço: descida em pé usa o avanço de descida.
    fn seguir(&mut self, l: &[P3], z_livre: f64) {
        self.ir([l[0][0], l[0][1]], z_livre);
        self.mergulhar(l[0][2]);
        for p in &l[1..] {
            let (xy, dz) = (geo::dist([p[0], p[1]], self.xy()), p[2] - self.pos[2]);
            if xy.hypot(dz) <= 1e-6 {
                continue;
            }
            let c = self.op.corte;
            self.pos = *p;
            self.movs.push(Mov::Reta { p: *p, f: if dz < -xy { c.avanco.min(c.avanco_z) } else { c.avanco } });
        }
    }
    fn arco(&mut self, p: P3, centro: P2, horario: bool, f: f64) {
        self.pos = p;
        self.movs.push(Mov::Arco { p, centro, horario, f });
    }
    /// Uma volta completa do laço, a partir do primeiro ponto dele.
    fn volta(&mut self, l: &[P2], tol: f64) {
        let mut l = l.to_vec();
        l.push(l[0]);
        for t in geo::com_arcos(&l, tol) {
            match t {
                Trecho::Reta(p) => self.reta(p),
                Trecho::Arco { fim, centro, horario } => self.arco([fim[0], fim[1], self.pos[2]], centro, horario, self.op.corte.avanco),
            }
        }
    }
    /// Desce de `pos.z` até `z` andando pelo laço; devolve o laço girado para começar onde parou.
    fn rampa(&mut self, l: &[P2], z: f64) -> Laco {
        let z0 = self.pos[2];
        let total = (z0 - z) / inclinacao(self.op);
        if total <= 1e-9 {
            return l.to_vec();
        }
        let (mut andou, mut i) = (0., 0);
        let f = avanco_de_rampa(self.op);
        let per = geo::perimetro(l);
        while total - andou > 1e-9 && i < 200_000 {
            let (a, b) = (l[i % l.len()], l[(i + 1) % l.len()]);
            let d = geo::dist(a, b);
            let k = if d > 0. { ((total - andou) / d).min(1.) } else { 1. };
            let q = [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k];
            andou += d * k;
            self.pos = [q[0], q[1], (z0 - andou * inclinacao(self.op)).max(z)];
            self.movs.push(Mov::Reta { p: self.pos, f });
            i += 1;
        }
        self.pos[2] = z;
        geo::comecar_em(l, total.rem_euclid(per))
    }
    /// Desce de `pos.z` até `z` em rampa dentro do trecho aberto `t` (a ferramenta está em `t[0]`), indo
    /// e voltando se ele for curto, e termina em `t[0]` já no fundo: o trecho inteiro ainda é cortado
    /// depois, sem sobrar a cunha da rampa nem passar por cima da ponte.
    fn rampa_no_trecho(&mut self, t: &[P2], z: f64) {
        let (z0, inc, f) = (self.pos[2], inclinacao(self.op), avanco_de_rampa(self.op));
        let total = (z0 - z) / inc;
        if total <= 1e-9 {
            return;
        }
        // `i`: último vértice alcançado; `antes`: vértice logo atrás de onde a rampa parou
        let (mut andou, mut i, mut ida, mut antes, mut passos) = (0., 0, true, 0, 0);
        while total - andou > 1e-9 && passos < 200_000 {
            let j = if ida { i + 1 } else { i - 1 };
            let (a, b) = (self.xy(), t[j]);
            let d = geo::dist(a, b);
            let k = if d > 0. { ((total - andou) / d).min(1.) } else { 1. };
            andou += d * k;
            let zk = if total - andou > 1e-9 { z0 - andou * inc } else { z };
            self.pos = [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, zk];
            self.movs.push(Mov::Reta { p: self.pos, f });
            passos += 1;
            if k < 1. {
                antes = i.min(j);
                break;
            }
            (i, antes) = (j, j);
            ida = i == 0 || (ida && i + 1 < t.len());
        }
        self.pos[2] = z;
        for p in t[..=antes].iter().rev() {
            self.reta(*p);
        }
    }
}

/// Na rampa vale o menor dos avanços.
fn avanco_de_rampa(op: &Operacao) -> f64 {
    op.corte.avanco.min(op.corte.avanco_z.max(0.25 * op.corte.avanco))
}

fn inclinacao(op: &Operacao) -> f64 {
    op.angulo_rampa.clamp(0.5, 30.).to_radians().tan()
}

/// Alturas dos passes, da primeira até o fundo, com passos iguais e no máximo `passe`.
pub fn niveis(topo: f64, fundo: f64, passe: f64) -> Vec<f64> {
    let h = topo - fundo;
    if h <= 1e-6 {
        return vec![];
    }
    let n = ((h / passe.max(0.01)) - 1e-6).ceil().max(1.) as usize;
    (1..=n).map(|k| if k == n { fundo } else { topo - h * k as f64 / n as f64 }).collect()
}

struct Alvos {
    /// região das faces ou dos laços de arestas
    regiao: Regiao,
    /// altura da face mais baixa escolhida
    z: Option<f64>,
    furos: Vec<Furo>,
    /// faces em triângulos, para a operação de superfície
    malha: Vec<[P3; 3]>,
}

#[derive(Clone, Copy, Debug)]
struct Furo {
    centro: P2,
    raio: f64,
    fundo: f64,
}

/// Leva os alvos para a máquina e confere se servem.
fn preparar(op: &Operacao, alvos: &[AlvoGeo], m: &Montado, erro: &mut Vec<Problema>) -> Alvos {
    let id = Some(op.id);
    let mut faces: Regiao = vec![];
    let mut arestas = vec![];
    let mut out = Alvos { regiao: vec![], z: None, furos: vec![], malha: vec![] };
    for a in alvos {
        match a {
            AlvoGeo::Face { normal, aneis } => {
                let n = m.quadro.direcao(*normal);
                if n[2].abs() < 0.9999 || (n[2] < 0. && !matches!(op.tipo, TipoOp::Contorno { .. })) {
                    erro.push(Problema::grave(Codigo::Alvo, id, "A face escolhida não está virada para a ferramenta. Troque o eixo da ferramenta na preparação ou escolha outra face.", &[]));
                    continue;
                }
                let aneis: Vec<Vec<P3>> = aneis.iter().map(|l| l.iter().map(|p| m.quadro.para_maquina(*p)).collect()).collect();
                let z = aneis.iter().flatten().map(|p| p[2]).fold(f64::MAX, f64::min);
                out.z = Some(out.z.map_or(z, |v: f64| v.min(z)));
                faces.extend(geo::normalizar(&aneis.iter().map(|l| l.iter().map(|p| [p[0], p[1]]).collect()).collect::<Vec<_>>()));
            }
            AlvoGeo::Cilindro { a, b, raio, interno } => {
                let (a, b) = (m.quadro.para_maquina(*a), m.quadro.para_maquina(*b));
                if !*interno || geo::dist([a[0], a[1]], [b[0], b[1]]) > 1e-3 {
                    erro.push(Problema::grave(Codigo::Alvo, id, "O cilindro escolhido não é um furo alinhado com a ferramenta.", &[]));
                    continue;
                }
                out.furos.push(Furo { centro: [a[0], a[1]], raio: *raio, fundo: a[2].min(b[2]) });
            }
            AlvoGeo::Aresta(l) => arestas.push(l.iter().map(|p| m.quadro.para_maquina(*p)).map(|p| [p[0], p[1]]).collect::<Vec<P2>>()),
            AlvoGeo::Malha(t) => out.malha.extend(t.iter().map(|t| t.map(|p| m.quadro.para_maquina(p)))),
        }
    }
    out.regiao = geo::somar(&faces);
    if !arestas.is_empty() {
        match geo::encadear(arestas, 0.01) {
            Ok(l) => out.regiao = geo::somar(&[out.regiao.clone(), geo::normalizar(&l)].concat()),
            Err(p) => erro.push(Problema::grave(Codigo::Alvo, id, "As arestas escolhidas não fecham um contorno: há uma ponta solta em X {0} Y {1}.", &p)),
        }
    }
    out
}

/// Gera o caminho de uma operação. `topo` é a altura em que o material começa.
pub fn gerar(op: &Operacao, alvos: &[AlvoGeo], amb: &Ambiente, topo: f64) -> Caminho {
    let id = Some(op.id);
    let mut out = Caminho::default();
    let e = &mut out.problemas;
    if let Err(m) = crate::biblioteca::validar(&op.ferramenta) {
        e.push(Problema::grave(Codigo::Dados, id, "Ferramenta incompleta: {0}.", &[]).com(m));
    }
    let c = op.corte;
    if ![c.avanco, c.avanco_z, c.passe_z].iter().all(|v| v.is_finite() && *v > 0.) || !(c.rpm.is_finite() && c.rpm > 0.) {
        e.push(Problema::grave(Codigo::Dados, id, "Rotação, avanços e passe precisam ser maiores que zero.", &[]));
    }
    if !(op.sobremetal.is_finite() && op.sobremetal >= 0. && op.sobrepasse.is_finite() && op.sobrepasse >= 0.) {
        e.push(Problema::grave(Codigo::Dados, id, "Sobremetal e sobrepasse não podem ser negativos.", &[]));
    }
    let feixe = op.ferramenta.tipo == TipoFerramenta::Feixe;
    let serve = match op.tipo {
        TipoOp::Contorno { .. } => matches!(op.ferramenta.tipo, TipoFerramenta::Topo | TipoFerramenta::Feixe),
        TipoOp::Furacao { .. } => matches!(op.ferramenta.tipo, TipoFerramenta::Topo | TipoFerramenta::Broca),
        TipoOp::Superficie { .. } => op.ferramenta.tipo == TipoFerramenta::Esferica,
        _ => op.ferramenta.tipo == TipoFerramenta::Topo,
    };
    if !serve {
        e.push(Problema::grave(Codigo::Dados, id, "Esta ferramenta não faz esta operação.", &[]));
    }
    let m = amb.montado;
    let topo = op.inicio.map_or(topo, |d| m.bloco.max[2] - d.max(0.));
    let a = preparar(op, alvos, m, e);
    if e.iter().any(|p| p.grave) {
        return out;
    }
    let mut cx = Caneta { movs: vec![], pos: [f64::NAN, f64::NAN, f64::NAN], op, seguro: m.z_seguro, aprox: amb.aproximacao.max(0.1) };
    let fundo = |auto: f64| match op.fundo {
        Fundo::Automatico => auto,
        Fundo::Profundidade(d) => topo - d,
    };
    let z_fim = match op.tipo {
        TipoOp::Faceamento { ao_longo_de_y } => {
            let z = fundo(a.z.unwrap_or(m.peca.max[2]));
            facear(&mut cx, m, topo, z, ao_longo_de_y);
            if cx.movs.is_empty() {
                out.problemas.push(Problema::aviso(Codigo::Ajuste, id, "Não há material acima do plano para facear.", &[]));
            }
            out.topo_novo = Some(z.min(topo));
            z
        }
        TipoOp::Contorno { lado, aneis } => {
            if a.regiao.is_empty() {
                out.problemas.push(Problema::grave(Codigo::Alvo, id, "Escolha uma face plana ou as arestas de um contorno fechado.", &[]));
                return out;
            }
            let z = fundo(m.peca.min[2] - op.sobrepasse);
            contorno(&mut cx, &a.regiao, lado, aneis, topo, z, amb, &mut out.problemas);
            if feixe { topo } else { z }
        }
        TipoOp::Bolsao => {
            if a.regiao.is_empty() {
                out.problemas.push(Problema::grave(Codigo::Alvo, id, "Escolha a face do fundo do bolsão ou as arestas de um contorno fechado.", &[]));
                return out;
            }
            let z = fundo(a.z.unwrap_or(m.peca.min[2] - op.sobrepasse));
            bolsao(&mut cx, &a.regiao, topo, z, amb, &mut out.problemas);
            z
        }
        TipoOp::Furacao { bicada, ponta_alem } => {
            if a.furos.is_empty() {
                out.problemas.push(Problema::grave(Codigo::Alvo, id, "Escolha a parede de um ou mais furos.", &[]));
                return out;
            }
            furar(&mut cx, &a.furos, topo, bicada, ponta_alem, m, &mut out.problemas)
        }
        TipoOp::Superficie { crista, ao_longo_de_y, camadas } => {
            let r = 0.5 * op.ferramenta.diametro;
            if !(crista.is_finite() && crista > 0. && crista < r) {
                out.problemas.push(Problema::grave(Codigo::Dados, id, "A altura de crista precisa ser maior que zero e menor que o raio da ponta, {0} mm.", &[r]));
                return out;
            }
            let regiao = if a.malha.is_empty() { amb.protecao.acima(m.peca.min[2] - 1.).to_vec() } else { superficie::sombra(&a.malha) };
            if regiao.is_empty() {
                out.problemas.push(Problema::grave(Codigo::Alvo, id, "Nenhuma parte da superfície escolhida está virada para a ferramenta: escolha outra face ou troque o eixo na preparação.", &[]));
                return out;
            }
            let alvo = if a.malha.is_empty() { amb.tris } else { a.malha.as_slice() };
            let queda = Queda::nova(amb.tris, r + op.sobremetal);
            let larga = geo::deslocar(&regiao, r + op.sobremetal);
            let pedido = superficie::Pedido {
                queda: &queda,
                regiao: &regiao,
                larga: &larga,
                alvo,
                raio: r,
                sobremetal: op.sobremetal,
                crista,
                por_y: ao_longo_de_y,
                tolerancia: amb.tolerancia,
                camadas: camadas.then_some((topo, op.corte.passe_z, op.ferramenta.diametro * op.corte.passo_lateral.clamp(0.05, 0.5))),
            };
            let Some(p) = pedido.passadas() else {
                out.problemas.push(Problema::grave(Codigo::Dados, id, "O programa passaria de {0} pontos: aumente a crista, o passe ou a ferramenta.", &[superficie::TETO_PONTOS as f64]));
                return out;
            };
            if p.em_pe {
                out.problemas.push(Problema::aviso(Codigo::Ajuste, id, "Há parede com mais de 75° ao lado dos passes: ali a crista passa da pedida. Troque a direção dos passes ou faça outra operação.", &[]));
            }
            for l in &p.linhas {
                cx.seguir(l, topo);
            }
            if p.linhas.is_empty() { topo } else { p.z_min }
        }
    };
    if !feixe && topo - z_fim > op.ferramenta.corte_util + 1e-6 {
        out.problemas.push(Problema::grave(Codigo::MaisFundoQueOCorte, id, "A operação desce {0} mm e a ferramenta só corta {1} mm.", &[topo - z_fim, op.ferramenta.corte_util]));
    }
    cx.subir_se_andou();
    out.movs = cx.movs;
    if out.movs.is_empty() && !out.problemas.iter().any(|p| p.grave || p.codigo == Codigo::Ajuste) {
        out.problemas.push(Problema::grave(Codigo::Alvo, id, "A operação não tem o que cortar: o fundo está no início ou acima dele.", &[]));
    }
    out
}

impl Caneta<'_> {
    fn subir_se_andou(&mut self) {
        if !self.movs.is_empty() {
            self.subir();
        }
    }
}

fn facear(c: &mut Caneta, m: &Montado, topo: f64, fundo: f64, por_y: bool) {
    let r = 0.5 * c.op.ferramenta.diametro;
    let passo = c.op.ferramenta.diametro * c.op.corte.passo_lateral.clamp(0.05, 0.5);
    // `u` ao longo dos passes, `v` de um passe para o outro
    let (u, v) = if por_y { (1, 0) } else { (0, 1) };
    let (u0, u1) = (m.bloco.min[u] - r - 2., m.bloco.max[u] + r + 2.);
    let p = |a: f64, b: f64| if por_y { [b, a] } else { [a, b] };
    let mut linhas = vec![m.bloco.min[v] - r + passo];
    while linhas[linhas.len() - 1] + r < m.bloco.max[v] - 1e-9 {
        linhas.push(linhas[linhas.len() - 1] + passo);
    }
    for z in niveis(topo, fundo, c.op.corte.passe_z) {
        c.ir(p(u0, linhas[0]), z);
        c.mergulhar(z);
        for (i, w) in linhas.iter().enumerate() {
            let (a, b) = if i % 2 == 0 { (u0, u1) } else { (u1, u0) };
            c.reta(p(a, *w));
            c.reta(p(b, *w));
        }
        c.subir();
    }
}

#[allow(clippy::too_many_arguments)]
fn contorno(c: &mut Caneta, regiao: &[Laco], lado: Lado, aneis: Aneis, topo: f64, fundo: f64, amb: &Ambiente, e: &mut Vec<Problema>) {
    let id = Some(c.op.id);
    let feixe = c.op.ferramenta.tipo == TipoFerramenta::Feixe;
    let d = 0.5 * c.op.ferramenta.diametro + c.op.sobremetal;
    let externos: Vec<Laco> = regiao.iter().filter(|l| geo::area_laco(l) > 0. && aneis != Aneis::Internos).cloned().collect();
    let internos: Vec<Laco> = regiao.iter().filter(|l| geo::area_laco(l) < 0. && aneis != Aneis::Externo).map(|l| l.iter().rev().copied().collect()).collect();
    // (laço da ferramenta, refugo do lado de fora)
    let mut lacos: Vec<(Laco, bool)> = vec![];
    let fora = |v: &[Laco], out: &mut Vec<(Laco, bool)>| {
        out.extend(geo::deslocar(&geo::somar(v), d).into_iter().map(|mut l| {
            if c.op.concordante {
                l.reverse();
            }
            (l, true)
        }));
    };
    let mut dentro = |v: &[Laco], out: &mut Vec<(Laco, bool)>| {
        for l in v {
            let r = geo::deslocar(std::slice::from_ref(l), -d);
            if r.is_empty() {
                e.push(Problema::grave(Codigo::NaoCabe, id, "A ferramenta de {0} mm não cabe por dentro do contorno.", &[c.op.ferramenta.diametro]));
            }
            out.extend(r.into_iter().map(|mut l| {
                if !c.op.concordante {
                    l.reverse();
                }
                (l, false)
            }));
        }
    };
    match lado {
        Lado::Automatico => {
            // furos antes: depois do contorno externo a peça pode sair do lugar
            dentro(&internos, &mut lacos);
            fora(&externos, &mut lacos);
        }
        Lado::Fora => fora(&[internos, externos].concat(), &mut lacos),
        Lado::Dentro => dentro(&[internos, externos].concat(), &mut lacos),
        Lado::Sobre => lacos.extend(internos.into_iter().chain(externos).map(|l| (l, false))),
    }
    if c.op.pontes > 0 && !(c.op.ponte_largura > 0. && (feixe || c.op.ponte_altura > 0.)) {
        e.push(Problema::grave(Codigo::Dados, id, "A largura e a altura da ponte precisam ser maiores que zero.", &[]));
        return;
    }
    let mut solta = false;
    for (l, por_fora) in lacos {
        // a ponte precisa deixar contorno para cortar
        if c.op.pontes > 0 && c.op.pontes as f64 * vao_da_ponte(c.op) >= geo::perimetro(&l) {
            e.push(Problema::grave(Codigo::Dados, id, "As pontes ocupam o contorno inteiro: use menos pontes ou pontes mais curtas.", &[]));
            continue;
        }
        solta |= por_fora && !feixe && c.op.pontes == 0 && fundo < amb.montado.peca.min[2] + 1e-6;
        if feixe {
            feixe_no_laco(c, &l, por_fora, lado == Lado::Sobre, topo, amb);
        } else {
            passes_no_laco(c, &l, topo, fundo, amb, e);
        }
    }
    if solta {
        e.push(Problema::aviso(Codigo::PecaSolta, id, "O último passe solta a peça do bloco: prenda a peça antes ou deixe material no fundo.", &[]));
    }
}

/// Trecho do caminho do centro da ferramenta que não corta até o fundo: a largura da ponte mais o
/// diâmetro, para sobrar a largura pedida no material.
fn vao_da_ponte(op: &Operacao) -> f64 {
    op.ponte_largura + op.ferramenta.diametro
}

/// Pontos no laço onde ficam as pontes, igualmente espaçados e longe do começo.
fn centros_das_pontes(l: &[P2], n: u32) -> Vec<P2> {
    let per = geo::perimetro(l);
    (0..n).map(|k| ponto_no_laco(l, per * (k as f64 + 0.5) / n as f64)).collect()
}

fn ponto_no_laco(l: &[P2], mut s: f64) -> P2 {
    for i in 0..l.len() {
        let (a, b) = (l[i], l[(i + 1) % l.len()]);
        let d = geo::dist(a, b);
        if s <= d && d > 0. {
            return [a[0] + (b[0] - a[0]) * s / d, a[1] + (b[1] - a[1]) * s / d];
        }
        s -= d;
    }
    l[0]
}

/// Comprimento no laço até o ponto dele mais próximo de `p`.
fn posicao_no_laco(l: &[P2], p: P2) -> f64 {
    let (mut s, mut melhor) = (0., (f64::MAX, 0.));
    for i in 0..l.len() {
        let (a, b) = (l[i], l[(i + 1) % l.len()]);
        let d = geo::dist(a, b);
        let t = if d > 0. { (((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / (d * d)).clamp(0., 1.) } else { 0. };
        let q = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        if geo::dist(p, q) < melhor.0 {
            melhor = (geo::dist(p, q), s + d * t);
        }
        s += d;
    }
    melhor.1
}

/// Uma volta do laço cortada nas bordas das pontes: (ponto final do trecho, o trecho é de ponte).
fn trechos_com_pontes(l: &[P2], centros: &[P2], meio_vao: f64) -> Vec<(P2, bool)> {
    let per = geo::perimetro(l);
    let s_centros: Vec<f64> = centros.iter().map(|p| posicao_no_laco(l, *p)).collect();
    let mut cortes: Vec<f64> = s_centros.iter().flat_map(|s| [(s - meio_vao).rem_euclid(per), (s + meio_vao).rem_euclid(per)]).collect();
    let mut s = 0.;
    for i in 0..l.len() {
        s += geo::dist(l[i], l[(i + 1) % l.len()]);
        cortes.push(s.min(per));
    }
    cortes.sort_by(f64::total_cmp);
    cortes.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    let mut antes = 0.;
    let mut out = vec![];
    for fim in cortes.into_iter().filter(|c| *c > 1e-6) {
        let meio = (antes + fim) / 2.;
        let na_ponte = s_centros.iter().any(|c| {
            let d = (meio - c).rem_euclid(per);
            d.min(per - d) < meio_vao
        });
        let p = if fim >= per - 1e-6 { l[0] } else { ponto_no_laco(l, fim) };
        out.push((p, na_ponte));
        antes = fim;
    }
    out
}

fn mergulha(op: &Operacao) -> bool {
    op.entrada == Entrada::Mergulho && op.ferramenta.corta_centro
}

fn passes_no_laco(c: &mut Caneta, l: &[P2], topo: f64, fundo: f64, amb: &Ambiente, e: &mut Vec<Problema>) {
    let ns = niveis(topo, fundo, c.op.corte.passe_z);
    if ns.is_empty() || !cabe_rampa(c.op, l, e) {
        return;
    }
    let mut l = geo::comecar_em(l, geo::meio_do_maior(l));
    let centros = centros_das_pontes(&l, c.op.pontes);
    let z_ponte = amb.montado.peca.min[2] + c.op.ponte_altura;
    c.ir(l[0], topo);
    c.mergulhar(topo);
    for z in ns {
        let com_ponte = !centros.is_empty() && z < z_ponte - 1e-9;
        // abaixo do topo da ponte a rampa para nele; o resto desce fora das pontes
        let z_entrada = if com_ponte { z_ponte.min(c.pos[2]) } else { z };
        if mergulha(c.op) {
            c.mergulhar(z_entrada);
        } else {
            l = c.rampa(&l, z_entrada);
        }
        if com_ponte {
            let trechos = trechos_com_pontes(&l, &centros, vao_da_ponte(c.op) / 2.);
            let mut i = 0;
            while i < trechos.len() {
                let (p, na_ponte) = trechos[i];
                if na_ponte {
                    // só sobe (ou fica): a entrada do passe já parou na altura da ponte
                    c.mergulhar(z_ponte);
                    c.reta(p);
                    i += 1;
                    continue;
                }
                // o trecho inteiro até a próxima ponte, a partir de onde a ferramenta está
                let mut t = vec![c.xy()];
                t.extend(trechos[i..].iter().take_while(|x| !x.1).map(|x| x.0));
                i += t.len() - 1;
                if c.pos[2] - z > 1e-9 {
                    let curto = geo::comprimento(&t) < 0.5 * c.op.ferramenta.diametro;
                    if mergulha(c.op) || curto {
                        if !c.op.ferramenta.corta_centro {
                            let aviso = Problema::aviso(Codigo::Ajuste, Some(c.op.id), "Há trecho curto demais entre pontes para a rampa: a fresa desce reto ali e precisa cortar no centro.", &[]);
                            if !e.contains(&aviso) {
                                e.push(aviso);
                            }
                        }
                        c.mergulhar(z);
                    } else {
                        c.rampa_no_trecho(&t, z);
                    }
                }
                for p in &t[1..] {
                    c.reta(*p);
                }
            }
        } else {
            c.volta(&l, arco_tol(amb));
        }
    }
    c.subir();
}

fn arco_tol(amb: &Ambiente) -> f64 {
    (0.2 * amb.tolerancia).clamp(0.0005, 0.005)
}

/// Fresa que não corta no centro deixa um miolo se a rampa anda menos que meio diâmetro.
fn cabe_rampa(op: &Operacao, l: &[P2], e: &mut Vec<Problema>) -> bool {
    if op.ferramenta.corta_centro {
        return true;
    }
    let ok = geo::caixa(&[l.to_vec()]).is_some_and(|(a, b)| geo::dist(a, b) >= 0.5 * op.ferramenta.diametro);
    if !ok {
        e.push(Problema::grave(Codigo::SemEntrada, Some(op.id), "Não há espaço para a rampa: esta fresa não corta no centro e não pode descer reto.", &[]));
    }
    ok
}

fn feixe_no_laco(c: &mut Caneta, l: &[P2], por_fora: bool, sobre: bool, topo: f64, amb: &Ambiente) {
    let l = geo::comecar_em(l, geo::meio_do_maior(l));
    let (a, b) = (l[0], l[1 % l.len()]);
    let d = geo::dist(a, b).max(1e-9);
    // refugo à esquerda ou à direita de quem anda, conforme o sentido e o lado
    let anti = geo::area_laco(&l) > 0.;
    let s = if anti == por_fora { 1. } else { -1. };
    let n = [s * (b[1] - a[1]) / d, -s * (b[0] - a[0]) / d];
    let mut inicio = a;
    if !sobre {
        // a perfuração fica no refugo; em furo pequeno a entrada encurta até caber
        let peca = amb.protecao.acima(amb.montado.peca.min[2] + 1e-3);
        let raio = 0.5 * c.op.ferramenta.diametro;
        let mut comp = c.op.entrada_feixe.max(0.);
        for _ in 0..8 {
            let p = [a[0] + n[0] * comp, a[1] + n[1] * comp];
            // por dentro, sem passar do outro lado do furo
            let livre = geo::area(&geo::intersectar(&geo::varrer(&[vec![p, a]], (raio - 0.02).max(0.01)), &peca)) < 0.01 && (por_fora || geo::dentro_do_laco(&l, p));
            if livre {
                inicio = p;
                break;
            }
            comp *= 0.5;
        }
    }
    c.ir(inicio, topo);
    c.movs.push(Mov::Liga);
    c.movs.push(Mov::Pausa(c.op.perfuracao.max(0.)));
    c.reta(a);
    let centros = centros_das_pontes(&l, c.op.pontes);
    if centros.is_empty() {
        c.volta(&l, arco_tol(amb));
    } else {
        // no feixe a ponte é um trecho com o feixe desligado
        let mut ligado = true;
        for (p, na_ponte) in trechos_com_pontes(&l, &centros, vao_da_ponte(c.op) / 2.) {
            if na_ponte == ligado {
                ligado = !na_ponte;
                if ligado {
                    c.movs.push(Mov::Liga);
                    c.movs.push(Mov::Pausa(c.op.perfuracao.max(0.)));
                } else {
                    c.movs.push(Mov::Desliga);
                }
            }
            c.reta(p);
        }
    }
    c.movs.push(Mov::Desliga);
    c.subir();
}

fn bolsao(c: &mut Caneta, regiao: &[Laco], topo: f64, fundo: f64, amb: &Ambiente, e: &mut Vec<Problema>) {
    let id = Some(c.op.id);
    let r = 0.5 * c.op.ferramenta.diametro;
    let d = r + c.op.sobremetal;
    // laço interno do fundo: ilha se há peça acima dele; se é a boca de um furo, a fresa passa por cima
    let sombra = amb.protecao.acima(fundo + 0.02);
    let regiao: Regiao = geo::somar(&regiao.iter().filter(|l| {
        let a = geo::area_laco(l);
        if a > 0. {
            return true;
        }
        let miolo: Laco = l.iter().rev().copied().collect();
        geo::area(&geo::intersectar(&[miolo], &sombra)) > 0.01 * a.abs()
    }).cloned().collect::<Vec<_>>());
    let ns = niveis(topo, fundo, c.op.corte.passe_z);
    if ns.is_empty() {
        return;
    }
    let passo = c.op.ferramenta.diametro * c.op.corte.passo_lateral.clamp(0.05, 0.5);
    let mut falta = 0.;
    for parte in geo::partes(&regiao) {
        let livre = geo::deslocar(&parte, -d);
        if livre.is_empty() {
            e.push(Problema::grave(Codigo::NaoCabe, id, "A ferramenta de {0} mm não cabe no bolsão.", &[c.op.ferramenta.diametro]));
            continue;
        }
        // canto que a fresa não alcança sobra sempre; pedaço maior que r² é passagem estreita
        falta += geo::partes(&geo::subtrair(&parte, &geo::deslocar(&livre, d + 0.005))).iter().map(|p| geo::area(p)).filter(|a| *a > r * r).sum::<f64>();
        for comp in geo::partes(&livre) {
            esvaziar(c, &comp, topo, &ns, passo, amb, e);
        }
    }
    if falta > 0. {
        e.push(Problema::aviso(Codigo::SobraMaterial, id, "A ferramenta não alcança {0} mm² do bolsão: use uma fresa menor para o resto.", &[falta]));
    }
}

/// Esvazia uma parte ligada: laços paralelos à parede, do meio para fora, em cada passe.
fn esvaziar(c: &mut Caneta, comp: &[Laco], topo: f64, ns: &[f64], passo: f64, amb: &Ambiente, e: &mut Vec<Problema>) {
    let tol = arco_tol(amb);
    let mut camadas: Vec<Vec<Laco>> = vec![];
    let mut k = 0.;
    loop {
        let mut v = geo::deslocar(comp, -k * passo);
        // resto menor que um risco: o laço de fora já cobre
        if k > 0. {
            v.retain(|l| geo::perimetro(l) > 0.05);
        }
        if v.is_empty() || camadas.len() > 5000 {
            break;
        }
        if !c.op.concordante {
            v.iter_mut().for_each(|l| l.reverse());
        }
        camadas.push(v);
        k += 1.;
    }
    camadas.reverse();
    let dia = c.op.ferramenta.diametro;
    let helice = (c.op.entrada == Entrada::Espiral).then(|| geo::centro_mais_fundo(comp)).flatten().map(|(p, f)| (p, (0.4 * dia).min(0.98 * f))).filter(|(_, r)| *r >= if c.op.ferramenta.corta_centro { 0.1 } else { 0.25 } * dia);
    let mut z0 = topo;
    for &z in ns {
        let mut entrou = false;
        if let Some((p, r)) = helice {
            let a = [p[0] + r, p[1]];
            c.ir(a, z0);
            c.mergulhar(z0);
            let meia = std::f64::consts::PI * r * inclinacao(c.op);
            let n = ((z0 - z) / meia).ceil().max(1.) as usize;
            for i in 1..=n + 2 {
                let lado = if i % 2 == 1 { -r } else { r };
                let zi = if i >= n { z } else { z0 + (z - z0) * i as f64 / n as f64 };
                let f = if i <= n { c.op.corte.avanco.min(c.op.corte.avanco_z.max(0.25 * c.op.corte.avanco)) } else { c.op.corte.avanco };
                c.arco([p[0] + lado, p[1], zi], p, false, f);
            }
            entrou = true;
        }
        for camada in &camadas {
            let mut resto: Vec<&Laco> = camada.iter().collect();
            while !resto.is_empty() {
                let aqui = c.xy();
                let perto = |l: &Laco| l.iter().map(|p| geo::dist(*p, aqui)).fold(f64::MAX, f64::min);
                let i = if entrou { (0..resto.len()).min_by(|a, b| perto(resto[*a]).total_cmp(&perto(resto[*b]))).unwrap_or(0) } else { 0 };
                let l = resto.swap_remove(i);
                let l2 = geo::comecar_em(l, if entrou { geo::vertice_perto(l, aqui) } else { geo::meio_do_maior(l) });
                if entrou && geo::segmento_dentro(comp, aqui, l2[0], 0.002) {
                    c.reta(l2[0]);
                    c.volta(&l2, tol);
                    continue;
                }
                if !cabe_rampa(c.op, l, e) {
                    return;
                }
                c.ir(l2[0], z0);
                c.mergulhar(z0);
                let l2 = if mergulha(c.op) {
                    c.mergulhar(z);
                    l2
                } else {
                    c.rampa(&l2, z)
                };
                c.volta(&l2, tol);
                entrou = true;
            }
        }
        z0 = z;
        c.subir();
    }
}

fn furar(c: &mut Caneta, furos: &[Furo], topo: f64, bicada: Option<f64>, ponta_alem: bool, m: &Montado, e: &mut Vec<Problema>) -> f64 {
    let f = &c.op.ferramenta;
    let id = Some(c.op.id);
    let broca = f.tipo == TipoFerramenta::Broca;
    if !broca && !f.corta_centro {
        e.push(Problema::grave(Codigo::SemEntrada, id, "Esta fresa não corta no centro e não pode furar.", &[]));
        return topo;
    }
    let ponta = if broca { 0.5 * f.diametro / (0.5 * f.angulo_ponta).to_radians().tan() } else { 0. };
    let mut resta: Vec<Furo> = vec![];
    for h in furos {
        if !resta.iter().any(|x| geo::dist(x.centro, h.centro) < 0.01) {
            resta.push(*h);
        }
        if f.diametro > 2. * h.raio + 0.02 {
            e.push(Problema::grave(Codigo::NaoCabe, id, "A ferramenta de {0} mm não cabe no furo de {1} mm.", &[f.diametro, 2. * h.raio]));
        } else if f.diametro < 2. * h.raio - 0.1 {
            e.push(Problema::aviso(Codigo::Ajuste, id, "O furo de {1} mm sai com {0} mm, o diâmetro da ferramenta.", &[f.diametro, 2. * h.raio]));
        }
    }
    let mut fundo = topo;
    let mut aqui = [m.bloco.min[0], m.bloco.min[1]];
    while !resta.is_empty() {
        let i = (0..resta.len()).min_by(|a, b| geo::dist(resta[*a].centro, aqui).total_cmp(&geo::dist(resta[*b].centro, aqui))).unwrap_or(0);
        let h = resta.swap_remove(i);
        aqui = h.centro;
        let z = match c.op.fundo {
            Fundo::Profundidade(d) => topo - d - if ponta_alem { ponta } else { 0. },
            Fundo::Automatico => {
                let passante = h.fundo <= m.peca.min[2] + 0.01;
                h.fundo - if passante { c.op.sobrepasse } else { 0. } - if passante || ponta_alem { ponta } else { 0. }
            }
        };
        if z >= topo - 1e-6 {
            continue;
        }
        fundo = fundo.min(z);
        c.ir(h.centro, topo);
        let ns = niveis(topo, z, bicada.filter(|q| *q > 0.).unwrap_or(f64::MAX));
        for (k, n) in ns.iter().enumerate() {
            if k > 0 {
                // sai inteira para soltar o cavaco e volta até perto do fundo já furado
                let fora = (topo + c.aprox).min(c.seguro);
                c.pos[2] = fora;
                c.movs.push(Mov::Rapido(c.pos));
                // nunca em rápido abaixo do bloco: ali está a mesa
                c.pos[2] = (ns[k - 1] + 0.5).max(m.bloco.min[2]).min(fora);
                c.movs.push(Mov::Rapido(c.pos));
            }
            c.mergulhar(*n);
        }
        c.subir();
    }
    fundo
}

#[cfg(test)]
mod testes_das_pontes {
    use super::*;

    /// Quadrado de 100, quatro pontes e vão de 10: 40 mm dos 400 mm ficam em ponte, e o caminho
    /// fecha no ponto de partida mesmo quando o laço começa em outro canto.
    #[test]
    fn soma_dos_trechos_de_ponte() {
        let l = [[0., 0.], [100., 0.], [100., 100.], [0., 100.]];
        let centros = centros_das_pontes(&l, 4);
        for giro in 0..4 {
            let mut g = l.to_vec();
            g.rotate_left(giro);
            let (mut p, mut ponte, mut total) = (g[0], 0., 0.);
            for (q, na_ponte) in trechos_com_pontes(&g, &centros, 5.) {
                let d = geo::dist(p, q);
                total += d;
                if na_ponte {
                    ponte += d;
                }
                p = q;
            }
            assert!((total - 400.).abs() < 1e-6 && (ponte - 40.).abs() < 1e-6, "{total} {ponte}");
            assert_eq!(p, g[0]);
        }
    }
}
