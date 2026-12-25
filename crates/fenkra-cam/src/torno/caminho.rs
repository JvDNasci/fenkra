// SPDX-License-Identifier: LGPL-2.1-or-later
//! Caminhos do torneamento externo. As coordenadas são `[z, r]` da ponta programada: na ferramenta
//! externa, o canto que encosta ao mesmo tempo na face e no diâmetro; no canal, a quina do lado da
//! castanha; na rosca, o bico do V.
//!
//! Regras: o rápido só anda ao longo do eixo com o raio fora do bruto ou por onde o passe anterior já
//! limpou; o centro da ponta redonda segue a peça engordada do raio dela, então canto vivo e canto de
//! dentro saem certos sem compensação na máquina.

use super::perfil::{self, PecaTorno};
use super::MontadoTorno;
use crate::geo::{self, P2};
use crate::operacoes::niveis;
use crate::problema::{Codigo, Problema};
use fenkra_core::cam::AlvoGeo;
use fenkra_core::torno::{OpTorno, TipoInserto, TipoTorno};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MovT {
    Rapido(P2),
    /// avanço em mm/min
    Reta(P2, f64),
    /// movimento preso à volta do fuso: passo em mm
    Rosca(P2, f64),
    /// pausa em segundos
    Pausa(f64),
}

/// Altura do filete externo de 60° no raio, em passos (d3 = d − 1,22687 P).
pub const FILETE: f64 = 0.613_435;

/// Trecho com filetes: de z menor a z maior, raio externo e altura do filete.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filete {
    pub z: [f64; 2],
    pub raio: f64,
    pub altura: f64,
}

pub struct Mesa<'a> {
    pub m: &'a MontadoTorno,
    pub peca: &'a PecaTorno,
    /// distância do material em que o rápido vira avanço
    pub folga: f64,
    /// onde começa o material na ponta livre, depois das operações anteriores
    pub frente: f64,
    /// maior ângulo de descida das ferramentas externas já usadas; `None` = o bruto está inteiro
    pub descida: Option<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct CaminhoTorno {
    pub movs: Vec<MovT>,
    pub problemas: Vec<Problema>,
    /// nova posição da ponta livre
    pub frente: Option<f64>,
    pub filete: Option<Filete>,
}

struct Caneta {
    movs: Vec<MovT>,
    pos: P2,
    /// raio fora do bruto
    fora: f64,
    f: f64,
}

impl Caneta {
    fn rapido(&mut self, p: P2) {
        if geo::dist(p, self.pos) > 1e-6 || self.pos[0].is_nan() {
            self.pos = p;
            self.movs.push(MovT::Rapido(p));
        }
    }
    /// Sai no raio até fora do bruto.
    fn sair(&mut self) {
        self.rapido([self.pos[0], self.fora]);
    }
    /// Por fora do bruto até `z`.
    fn ir(&mut self, z: f64) {
        self.sair();
        self.rapido([z, self.fora]);
    }
    fn reta(&mut self, p: P2) {
        if geo::dist(p, self.pos) > 1e-6 {
            self.pos = p;
            self.movs.push(MovT::Reta(p, self.f));
        }
    }
}

/// Dados que não fazem sentido, antes de qualquer conta.
pub fn dados(op: &OpTorno, m: &fenkra_core::torno::MaquinaTorno) -> Vec<Problema> {
    let id = Some(op.id);
    let f = &op.ferramenta;
    let mut e = vec![];
    if f.tipo != op.tipo.inserto() {
        e.push(Problema::grave(Codigo::Dados, id, "Esta ferramenta não faz esta operação.", &[]));
    }
    if ![op.rpm, op.avanco, op.passe].iter().all(|v| v.is_finite() && *v > 0.) {
        e.push(Problema::grave(Codigo::Dados, id, "Rotação, avanços e passe precisam ser maiores que zero.", &[]));
    }
    if !(op.sobremetal.is_finite() && op.sobremetal >= 0.) {
        e.push(Problema::grave(Codigo::Dados, id, "O sobremetal não pode ser negativo.", &[]));
    }
    let serve = match f.tipo {
        TipoInserto::Externa => f.raio_ponta.is_finite() && (0.05..=20.).contains(&f.raio_ponta) && (1. ..=89.).contains(&f.angulo_descida),
        TipoInserto::Canal => f.largura.is_finite() && f.largura > 0. && f.alcance > 0.,
        TipoInserto::Rosca => f.largura.is_finite() && f.largura > 0.,
    };
    if !serve {
        e.push(Problema::grave(Codigo::Dados, id, "Medidas da ferramenta fora do que faz sentido: confira o raio da ponta, a largura e os ângulos.", &[]));
    }
    if op.rpm > m.rpm_max + 1e-6 || op.rpm < m.rpm_min - 1e-6 {
        e.push(Problema::grave(Codigo::Dados, id, "S {0} está fora da faixa da máquina ({1} a {2}).", &[op.rpm, m.rpm_min, m.rpm_max]));
    }
    if op.tipo == TipoTorno::Rosca {
        if !(op.passo.is_finite() && op.passo > 0.) || op.passadas == 0 || op.profundidade.is_some_and(|h| !(h.is_finite() && h > 0.)) {
            e.push(Problema::grave(Codigo::Dados, id, "Passo, profundidade e número de passadas da rosca precisam ser maiores que zero.", &[]));
        } else if op.passo * op.rpm > m.avanco_max + 1e-6 {
            e.push(Problema::grave(Codigo::Dados, id, "A rosca pede avanço de {0} mm/min e a máquina só faz {1}: baixe a rotação.", &[op.passo * op.rpm, m.avanco_max]));
        }
    } else if op.avanco * op.rpm > m.avanco_max + 1e-6 {
        e.push(Problema::grave(Codigo::Dados, id, "O avanço de {0} mm/min passa do máximo da máquina, {1}.", &[op.avanco * op.rpm, m.avanco_max]));
    }
    if op.tipo == TipoTorno::Acabamento && op.avanco > f.raio_ponta {
        e.push(Problema::aviso(Codigo::Ajuste, id, "O avanço por volta é maior que o raio da ponta: a superfície sai com riscos.", &[]));
    }
    if op.tipo == TipoTorno::Desbaste && op.passe > 0. && op.sobremetal > op.passe {
        e.push(Problema::aviso(Codigo::Ajuste, id, "O sobremetal é maior que um passe: o acabamento vai cortar demais de uma vez.", &[]));
    }
    e
}

/// Caminho de uma operação com dados já conferidos por [`dados`].
pub fn gerar(op: &OpTorno, alvo: Option<&AlvoGeo>, x: &Mesa) -> CaminhoTorno {
    let mut out = CaminhoTorno::default();
    let mut c = Caneta { movs: vec![], pos: [f64::NAN; 2], fora: x.m.raio_bruto + x.folga, f: op.avanco * op.rpm };
    match op.tipo {
        TipoTorno::Facear => {
            facear(&mut c, op, x);
            if c.movs.is_empty() {
                out.problemas.push(Problema::aviso(Codigo::Ajuste, Some(op.id), "Não há sobra na ponta livre para facear.", &[]));
            } else {
                out.frente = Some(op.sobremetal);
            }
        }
        TipoTorno::Desbaste => desbastar(&mut c, op, x, &mut out.problemas),
        TipoTorno::Acabamento => acabar(&mut c, op, x),
        TipoTorno::Canal => canais(&mut c, op, x, &mut out.problemas),
        TipoTorno::Rosca => out.filete = rosquear(&mut c, op, alvo, x, &mut out.problemas),
    }
    if !c.movs.is_empty() {
        c.sair();
    }
    out.movs = c.movs;
    if out.movs.is_empty() && out.problemas.is_empty() {
        out.problemas.push(Problema::grave(Codigo::Alvo, Some(op.id), "A operação não tem o que cortar.", &[]));
    }
    out
}

fn facear(c: &mut Caneta, op: &OpTorno, x: &Mesa) {
    let rn = op.ferramenta.raio_ponta;
    for z in niveis(x.frente, op.sobremetal, op.passe) {
        c.ir(z);
        // passa do centro o raio da ponta: não fica um bico no meio
        c.reta([z, -rn]);
        c.reta([z + 0.5, -rn]);
    }
}

fn desbastar(c: &mut Caneta, op: &OpTorno, x: &Mesa, e: &mut Vec<Problema>) {
    let rn = op.ferramenta.raio_ponta;
    let m = x.m;
    let muro = m.raio_bruto + 5.;
    let alvo = perfil::com_sombra(&perfil::regiao(&x.peca.externo, m.limite, muro), op.ferramenta.angulo_descida);
    // lugar do centro da ponta redonda
    let centro = geo::deslocar(&alvo, rn + op.sobremetal);
    let de = x.frente + x.folga + rn;
    let menor = perfil::menor_raio(&x.peca.externo, m.limite, 0.);
    let topo = m.raio_bruto + rn;
    let ns = niveis(topo, menor + rn + op.sobremetal, op.passe);
    if ns.is_empty() {
        e.push(Problema::aviso(Codigo::Ajuste, Some(op.id), "O bruto já está na medida do desbaste: não há passe a fazer.", &[]));
        return;
    }
    let mut antes = topo;
    for r in ns {
        for [a, b] in perfil::livres(&centro, r, de, m.limite - 50.) {
            let da_frente = a > de - 1e-6;
            // o que está na frente da ponta já faceada é ar; o vão menor que um passe sai no contorno
            if (da_frente && b - rn > x.frente - 1e-6) || (!da_frente && a - b < 0.1) {
                continue;
            }
            c.ir(a - rn);
            if da_frente {
                c.rapido([a - rn, r - rn]);
            } else {
                // vale atrás de um ressalto: desce em avanço a partir do passe anterior
                c.rapido([a - rn, (antes - rn + 0.5).min(c.fora)]);
                c.reta([a - rn, r - rn]);
            }
            c.reta([b - rn, r - rn]);
            c.reta([b - rn + 0.5, r - rn + 0.5]);
        }
        antes = r;
    }
    // uma volta no contorno tira os degraus dos passes
    contornar(c, &centro, rn, x);
}

fn acabar(c: &mut Caneta, op: &OpTorno, x: &Mesa) {
    let rn = op.ferramenta.raio_ponta;
    let alvo = perfil::com_sombra(&perfil::regiao(&x.peca.externo, x.m.limite, x.m.raio_bruto + 5.), op.ferramenta.angulo_descida);
    contornar(c, &geo::deslocar(&alvo, rn + op.sobremetal), rn, x);
}

/// Segue a borda do lugar do centro, da ponta livre até sair do bruto na parede da castanha.
fn contornar(c: &mut Caneta, centro: &[geo::Laco], rn: f64, x: &Mesa) {
    let ponta = x.peca.externo.last().map_or(0., |p| p[1]);
    let l = perfil::borda(centro, (ponta - 1.).max(0.), x.m.raio_bruto + rn + 1.);
    let Some(p) = l.first() else { return };
    // a frente ainda pode ter sobra: entra por fora dela
    let z = p[0].max(x.frente + rn) + x.folga;
    c.ir(z - rn);
    c.rapido([z - rn, p[1] - rn]);
    for p in &l {
        c.reta([p[0] - rn, p[1] - rn]);
    }
}

/// Mergulhos em cada rebaixo que as ferramentas externas de antes não alcançam.
fn canais(c: &mut Caneta, op: &OpTorno, x: &Mesa, e: &mut Vec<Problema>) {
    let id = Some(op.id);
    let (m, w) = (x.m, op.ferramenta.largura);
    let peca = perfil::regiao(&x.peca.externo, m.limite, m.raio_bruto + 5.);
    let feito = perfil::com_sombra(&peca, x.descida.unwrap_or(1.));
    let mut achou = false;
    let mut faixas: Vec<[f64; 2]> = geo::subtrair(&feito, &peca).iter().filter(|l| geo::area_laco(l) > 0.02).filter_map(|l| {
        let (a, b) = geo::caixa(std::slice::from_ref(l))?;
        // risco fino é arredondamento; atrás do limite é a barra
        (b[1] - a[1] > 0.02 && b[0] > m.limite + 0.01).then_some([a[0].max(m.limite), b[0]])
    }).collect();
    faixas.sort_by(|a, b| b[1].total_cmp(&a[1]));
    // o que as operações de antes deixaram, como perfil
    let mut resta = perfil::borda(&feito, 0., m.raio_bruto + 4.);
    resta.reverse();
    for [a, b] in faixas {
        achou = true;
        let mut pos = vec![];
        if b - a >= w - 1e-3 {
            // do lado da ponta livre para a castanha, com um quinto de sobreposição
            let mut z = b - w;
            while z > a + 1e-6 {
                pos.push(z);
                z -= 0.8 * w;
            }
            pos.push(a);
        } else if perfil::maior_raio(&x.peca.externo, b - w, b) <= perfil::maior_raio(&x.peca.externo, a, b) + 1e-3 && b - w > m.limite - 1e-6 {
            // vão aberto do lado da castanha
            pos.push(b - w);
        } else {
            e.push(Problema::grave(Codigo::NaoCabe, id, "O canal de {0} mm em Z {1} é mais estreito que a lâmina de {2} mm.", &[b - a, a, w]));
            continue;
        }
        for z in pos {
            let r = perfil::maior_raio(&x.peca.externo, z, z + w) + op.sobremetal;
            // sem ferramenta externa antes, o bruto está inteiro
            let topo = if x.descida.is_some() { (perfil::maior_raio(&resta, z, z + w) + 1.).min(m.raio_bruto) } else { m.raio_bruto };
            if topo - r > op.ferramenta.alcance + 1e-6 {
                e.push(Problema::grave(Codigo::MaisFundoQueOCorte, id, "O canal pede {0} mm de profundidade e a lâmina só entra {1} mm.", &[topo - r, op.ferramenta.alcance]));
                return;
            }
            c.ir(z);
            c.rapido([z, topo + x.folga.min(1.)]);
            // desce por vez e recua um pouco para quebrar o cavaco
            let ns = niveis(topo, r, op.passe);
            let n = ns.len();
            for (k, q) in ns.into_iter().enumerate() {
                c.reta([z, q]);
                if k + 1 < n {
                    c.reta([z, q + 0.2]);
                }
            }
            // uma volta parado: o fundo sai redondo
            c.movs.push(MovT::Pausa((60. / op.rpm.max(1.)).max(0.05)));
        }
    }
    if !achou {
        e.push(Problema::aviso(Codigo::Ajuste, id, "Não há canal que a ferramenta externa não alcance.", &[]));
    }
}

fn rosquear(c: &mut Caneta, op: &OpTorno, alvo: Option<&AlvoGeo>, x: &Mesa, e: &mut Vec<Problema>) -> Option<Filete> {
    let id = Some(op.id);
    let Some(AlvoGeo::Cilindro { a, b, raio, interno: false }) = alvo else {
        e.push(Problema::grave(Codigo::Alvo, id, "Escolha a face cilíndrica externa que recebe a rosca.", &[]));
        return None;
    };
    let (p, q) = (x.m.quadro.para_maquina(*a), x.m.quadro.para_maquina(*b));
    if p[0].hypot(p[1]).max(q[0].hypot(q[1])) > 5e-3 {
        e.push(Problema::grave(Codigo::Alvo, id, "A face escolhida para a rosca não está no eixo da peça.", &[]));
        return None;
    }
    let (mut z0, z1) = (p[2].min(q[2]), p[2].max(q[2]));
    if let Some(l) = op.comprimento {
        if !(l.is_finite() && l > 0.) {
            e.push(Problema::grave(Codigo::Dados, id, "O comprimento da rosca precisa ser maior que zero.", &[]));
            return None;
        }
        z0 = z0.max(z1 - l);
    }
    let h = op.profundidade.unwrap_or(FILETE * op.passo);
    if h >= *raio || op.ferramenta.largura < 2. * h * 30_f64.to_radians().tan() - 1e-6 {
        e.push(Problema::grave(Codigo::NaoCabe, id, "O filete de {0} mm não cabe: confira o passo, o diâmetro e a largura da pastilha.", &[h]));
        return None;
    }
    // três passos de corrida para o eixo pegar a velocidade antes do primeiro filete
    let ini = z1 + (3. * op.passo).max(x.folga);
    let n = f64::from(op.passadas);
    for k in 1..=op.passadas {
        // a mesma área de cavaco em cada passada: a profundidade cresce com a raiz
        let r = raio - h * (f64::from(k) / n).sqrt();
        c.ir(ini);
        c.rapido([ini, r]);
        c.pos = [z0, r];
        c.movs.push(MovT::Rosca(c.pos, op.passo));
        c.sair();
    }
    Some(Filete { z: [z0, z1], raio: *raio, altura: h })
}
